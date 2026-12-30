//! The card shared (`card.rs`): several tasks over one `Card`, stepped in
//! the orders seeds draw, as threads of a host would run them.

use std::boxed::Box;
use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::vec::Vec;

use super::card::{Card, Open, Parts, level};
use super::device::Whole;
use super::error::{Error, ErrorKind};
use super::gc::v12_0_regs::CP_DEBUG;
use super::iface::{Engine, MAX_QUEUES};
use super::ih::v7_0::{IrqEvent, PlatformIrqIo};
use super::ledger::Op;
use super::mem::VramBlock;
use super::mes::v12_api_defs::{
    MES_SCH_API_INV_TLBS, MES_SCH_API_QUERY_SCHEDULER_STATUS, MES_SCH_API_REMOVE_QUEUE,
    MES_SCH_API_RESET, MES_SCH_API_RESUME, MES_SCH_API_SUSPEND,
};
use super::mock::sink::Sink;
use super::mock::{MockPlatform, Target, What, Which, draw};
use super::platform::{Driver, FenceWord, Platform, block, wreg32};
use super::pm4::{HANG_MS, IndirectBuffer};
use super::smu::v14_0_2::SmuMetrics;
use super::step::{self, Until};
use super::sync::{Solo, Token};
use super::tests::{SVGA_72, SVGA_SURFACE};
use super::vm::MemType;

type Task<'a> = Pin<Box<dyn Future<Output = ()> + 'a>>;

pub(super) fn card(p: &MockPlatform) -> Box<Card<Solo>> {
    let card = Card::boxed();
    block(p, card.bring_up(p, &mut Token::root(), |_, _| ())).expect("bring-up");
    card
}

async fn open(p: &MockPlatform, card: &Card<Solo>) -> Result<Box<Open>, Error> {
    card.open_boxed(p, &mut Token::root()).await
}

async fn block_of(p: &MockPlatform, card: &Card<Solo>) -> Result<VramBlock, Error> {
    card.ask(
        p,
        &mut Token::root(),
        Op::Alloc,
        async |whole, _, held, _| {
            let mut blocks = [VramBlock(0)];
            whole.alloc_blocks(held, &mut blocks, false)?;
            Ok(blocks[0])
        },
    )
    .await
}

pub(super) fn free_vram(p: &MockPlatform, card: &Card<Solo>) -> u64 {
    let look =
        async |whole: &Whole, _: &Parts<'_, Solo>, held: &mut _, _| Ok(whole.free_vram_bytes(held));
    block(p, card.ask(p, &mut Token::root(), Op::Look, look)).expect("a live card")
}

pub(super) async fn metrics(p: &MockPlatform, card: &Card<Solo>) -> Result<SmuMetrics, Error> {
    card.ask(
        p,
        &mut Token::root(),
        Op::Sense,
        async |whole, _, held, _| whole.metrics(p, held).await,
    )
    .await
}

pub(super) async fn give_back(
    p: &MockPlatform,
    card: &Card<Solo>,
    block: VramBlock,
) -> Result<(), Error> {
    card.ask(
        p,
        &mut Token::root(),
        Op::Free,
        async |whole, _, held, _| {
            whole.free_blocks(held, &[block]);
            Ok(())
        },
    )
    .await
}

pub(super) async fn queue(
    p: &MockPlatform,
    card: &Card<Solo>,
    open: &Open,
    engine: Engine,
) -> Result<(u32, FenceWord), Error> {
    let fence = FenceWord::alloc(p).await?;
    let free = &mut Token::root();
    let id = (card.create_queue(p, free, open, engine, fence, |_, _| ())).await?;
    Ok((id, fence))
}

pub(super) fn play(
    p: &MockPlatform,
    tasks: impl IntoIterator<Item = impl Future<Output = ()>>,
    mut pick: impl FnMut(u64, &[usize]) -> usize,
) {
    let mut turn = 0;
    step::interleave(tasks, |running| {
        if let Until::Time(at) = p.resume().take()
            && at > p.now_us()
        {
            p.wait(Until::Time(at), 0);
        }
        turn += 1;
        pick(turn, running)
    });
}

async fn reached(p: &MockPlatform, card: &Card<Solo>, open: &Open, id: u32, seq: u64) {
    for _ in 0..100_000 {
        let at = card.queue(&mut Token::root(), open, id).expect("queue");
        if at.done >= seq {
            return;
        }
        if at.video {
            card.pump(p, &mut Token::root()).await.expect("pump");
        }
        step::pause_us(p, 20).await;
    }
    panic!("fence of queue {id} never reached {seq}");
}

#[test]
fn a_submit_lands_while_the_card_answers_another() {
    for seed in 0..32u64 {
        let p = MockPlatform::new(false, false);
        let card = card(&p);
        let asks = block(&p, open(&p, &card)).unwrap();
        let submits = block(&p, open(&p, &card)).unwrap();
        let (id, ring) = block(&p, queue(&p, &card, &submits, Engine::Graphics)).unwrap();
        let talking = Cell::new(false);
        let (landed, answered) = (Cell::new(0), Cell::new(0));

        let talk: Task<'_> = Box::pin(async {
            let said = (card.enter(
                &p,
                &mut Token::root(),
                Op::Map,
                &asks,
                async |_, _, _, _| {
                    talking.set(true);
                    for _ in 0..50 {
                        step::pause_us(&p, 100).await;
                    }
                    talking.set(false);
                    Ok(())
                },
            ))
            .await;
            said.expect("the conversation");
        });
        let submit: Task<'_> = Box::pin(async {
            while !talking.get() {
                step::rest(&p, 0).await;
            }
            let seq = card.submit(&p, &mut Token::root(), &submits, id, &[]);
            assert!(talking.get(), "seed {seed}: the submit waited the turn out");
            landed.set(seq.expect("a submission"));
        });
        let ask: Task<'_> = Box::pin(async {
            while !talking.get() {
                step::rest(&p, 0).await;
            }
            let free = (card.ask(
                &p,
                &mut Token::root(),
                Op::Look,
                async |whole, _, held, _| Ok(whole.free_vram_bytes(held)),
            ))
            .await;
            assert!(
                talking.get(),
                "seed {seed}: the ask waited the conversation out"
            );
            answered.set(free.expect("an answer"));
        });
        play(&p, [talk, submit, ask], |turn, _| {
            draw(seed, "card", turn) as usize
        });

        assert_ne!(landed.get(), 0);
        assert_ne!(answered.get(), 0);
        block(&p, reached(&p, &card, &submits, id, landed.get()));
        block(
            &p,
            card.close(&p, &mut Token::root(), &submits, |_, _, _| ()),
        );
        block(&p, card.close(&p, &mut Token::root(), &asks, |_, _, _| ()));
        p.dma_free(ring.page());
        assert!(!card.lost());
        assert_eq!(p.errors(), Vec::<std::string::String>::new());
    }
}

#[test]
fn a_map_and_an_alloc_land_beside_a_video_start_and_a_modeset() {
    for (seed, modeset) in (0..8u64).flat_map(|seed| [(seed, false), (seed, true)]) {
        let p = MockPlatform::new(false, modeset);
        let mut monitor = Sink::monitor(Sink::edid_of(2));
        monitor.live_needs = Some((1, 1));
        p.plug(0, 2, Some(monitor));
        let card = card(&p);
        let open = block(&p, open(&p, &card)).unwrap();
        let what = if modeset { "modeset" } else { "video start" };
        // 0 before the long conversation, 1 within it, 2 after.
        let long = Cell::new(0);
        let allocated = Cell::new(None);

        let talk: Task<'_> = Box::pin(async {
            let said = (card.ask(
                &p,
                &mut Token::root(),
                Op::Settle,
                async |whole, v, held, _| {
                    long.set(1);
                    let said = match modeset {
                        true => (whole.settle_display(&p, held, Some((&SVGA_72, SVGA_SURFACE))))
                            .await
                            .0
                            .map(|lit| assert!(lit, "seed {seed}: the mode is not lit")),
                        false => whole.ensure_video(&p, held, v).await,
                    };
                    long.set(2);
                    said
                },
            ))
            .await;
            said.unwrap_or_else(|e| panic!("seed {seed}: the {what}: {e:?}"));
        });
        let map: Task<'_> = Box::pin(async {
            while long.get() == 0 {
                step::rest(&p, 0).await;
            }
            let va = (card.enter(
                &p,
                &mut Token::root(),
                Op::Map,
                &open,
                async |whole, _, held, room| {
                    whole
                        .alloc_and_map(&p, held, &mut room.space, 1, false, MemType::Uc)
                        .await
                },
            ))
            .await;
            assert_eq!(long.get(), 1, "seed {seed}: the map waited the {what} out");
            va.expect("a map");
        });
        let alloc: Task<'_> = Box::pin(async {
            while long.get() == 0 {
                step::rest(&p, 0).await;
            }
            let mut out = [VramBlock(0)];
            let got = (card.ask(
                &p,
                &mut Token::root(),
                Op::Alloc,
                async |whole, _, held, _| whole.alloc_blocks(held, &mut out, false),
            ))
            .await;
            assert_eq!(
                long.get(),
                1,
                "seed {seed}: the alloc waited the {what} out"
            );
            got.expect("an alloc");
            allocated.set(Some(out[0]));
        });
        // The long conversation alone until it is within, then the others
        // alone for as long as they could ever need, then any.
        let mut within = 0u64;
        play(&p, [talk, map, alloc], |turn, running| {
            let others: Vec<_> = (0..running.len()).filter(|&i| running[i] != 0).collect();
            match long.get() {
                0 => running.iter().position(|&task| task == 0).unwrap_or(0),
                1 if within < 10_000 && !others.is_empty() => {
                    within += 1;
                    others[draw(seed, "card", turn) as usize % others.len()]
                }
                _ => draw(seed, "card", turn) as usize,
            }
        });

        let given = [allocated.get().expect("an alloc")];
        let give = async |whole: &Whole, _: &Parts<'_, Solo>, held: &mut _, _| {
            whole.free_blocks(held, &given);
            Ok(())
        };
        block(&p, card.ask(&p, &mut Token::root(), Op::Free, give)).unwrap();
        block(&p, card.close(&p, &mut Token::root(), &open, |_, _, _| ()));
        assert!(!card.lost(), "seed {seed}");
        assert_eq!(p.errors(), Vec::<std::string::String>::new(), "seed {seed}");
    }
}

/// An unmap from a space with a queue, looked at each time it waits by a
/// host that submits meanwhile. The entries stand until the scheduler has
/// suspended the queues and are gone before it is asked to invalidate;
/// nothing handed in runs until it resumes them, the other open's queue
/// included; and no submission is refused.
#[test]
fn an_unmap_holds_every_queue_while_it_clears_but_refuses_no_submission() {
    let p = MockPlatform::new(false, false);
    let card = card(&p);
    let mine = block(&p, open(&p, &card)).unwrap();
    let beside = block(&p, open(&p, &card)).unwrap();
    let (id, ring) = block(&p, queue(&p, &card, &mine, Engine::Graphics)).unwrap();
    let (other, ring_beside) = block(&p, queue(&p, &card, &beside, Engine::Graphics)).unwrap();
    let mem = block(&p, block_of(&p, &card)).unwrap();
    let map = async || {
        (card.enter(
            &p,
            &mut Token::root(),
            Op::Map,
            &mine,
            async |whole, _, held, room| {
                let va = (whole.map(&p, held, &mut room.space, &[mem], MemType::Uc)).await?;
                Ok((va, room.space.root_pd_addr() & !0xfff))
            },
        ))
        .await
    };
    let (va, root) = block(&p, map()).unwrap();
    let queues = [(&*mine, id), (&*beside, other)];
    let done = |open: &Open, queue| card.queue(&mut Token::root(), open, queue).unwrap().done;

    let before = p.mes_opcodes().len();
    let mut answered = Vec::new();
    let mut landed = [0; 2];
    let mut free = Token::root();
    let unmap = card.enter(
        &p,
        &mut free,
        Op::Unmap,
        &mine,
        async |whole, v, held, room| whole.unmap(&p, held, v, &mut room.space, va, 1).await,
    );
    step::drive(unmap, || {
        let commands = p.mes_opcodes().len() - before;
        let stands = p.gpu_sees(root, va, false).is_some();
        assert_eq!(stands, commands == 0, "after {commands} commands");
        for ((open, queue), landed) in queues.into_iter().zip(&mut landed) {
            let seq = card.submit(&p, &mut Token::root(), open, queue, &[]);
            *landed = seq.expect("a submission");
            assert_eq!(done(open, queue), 0, "after {commands} commands");
        }
        answered.push(commands);
        p.wait(p.resume().take(), 0);
    })
    .expect("unmap");
    assert_eq!(answered, [0, 2, 4]);
    let query = MES_SCH_API_QUERY_SCHEDULER_STATUS;
    assert_eq!(
        &p.mes_opcodes()[before..],
        &[
            (0, MES_SCH_API_SUSPEND),
            (0, query),
            (1, MES_SCH_API_INV_TLBS),
            (1, query),
            (0, MES_SCH_API_RESUME),
            (0, query)
        ]
    );
    for ((open, queue), landed) in queues.into_iter().zip(landed) {
        assert_ne!(landed, 0);
        assert_eq!(done(open, queue), landed);
    }
    assert_eq!(block(&p, map()).unwrap().0, va);

    block(&p, card.close(&p, &mut Token::root(), &mine, |_, _, _| ()));
    block(
        &p,
        card.close(&p, &mut Token::root(), &beside, |_, _, _| ()),
    );
    block(&p, give_back(&p, &card, mem)).unwrap();
    for word in [ring, ring_beside] {
        p.dma_free(word.page());
    }
    assert!(!card.lost());
    p.assert_never_violated();
}

#[test]
fn an_answer_that_came_in_time_is_found_by_a_host_that_comes_back_late() {
    let p = MockPlatform::new(false, false);
    let card = card(&p);
    let open = block(&p, open(&p, &card)).unwrap();
    p.delay_psp_fences(5000);
    let create = queue(&p, &card, &open, Engine::Video);
    step::drive(create, || p.delay_us(2_000_100)).expect("a video queue");

    block(&p, card.close(&p, &mut Token::root(), &open, |_, _, _| ()));
    let idle = async |whole: &Whole, v: &Parts<'_, Solo>, held: &mut Token<level::Whole>, _| {
        whole.watch_video(&p, held, v, 1000).await
    };
    while block(&p, card.ask(&p, &mut Token::root(), Op::Watch, idle)).unwrap() {}
    assert!(!card.lost());
    assert_eq!(p.errors(), Vec::<std::string::String>::new());
}

#[test]
fn concurrent_closes_return_each_live_queue_once() {
    for seed in 0..48u64 {
        let p = MockPlatform::new(false, false);
        let card = card(&p);
        let free_at_first = free_vram(&p, &card);
        let client = async |n: u64| {
            let open = open(&p, &card).await.expect("open");
            let engine = match draw(seed, "engine", n) % 3 {
                0 => Engine::Video,
                _ => Engine::Graphics,
            };
            let (id, ring) = queue(&p, &card, &open, engine).await.expect("queue");
            let seq = card.submit(&p, &mut Token::root(), &open, id, &[]).unwrap();
            reached(&p, &card, &open, id, seq).await;
            let mut forgotten = Vec::new();
            card.close(&p, &mut Token::root(), &open, |queue, _, _| {
                forgotten.push(queue)
            })
            .await;
            assert_eq!(forgotten, [id], "seed {seed}");
            p.dma_free(ring.page());
        };
        play(&p, (0..4).map(client), |turn, _| {
            draw(seed, "card", turn) as usize
        });
        // The video block is powered down once it has stood idle.
        let idle = async |whole: &Whole, v: &Parts<'_, Solo>, held: &mut Token<level::Whole>, _| {
            whole.watch_video(&p, held, v, 1000).await
        };
        while block(&p, card.ask(&p, &mut Token::root(), Op::Watch, idle)).unwrap() {}

        let free_at_last = free_vram(&p, &card);
        assert_eq!(free_at_last, free_at_first, "seed {seed}");
        assert!(!card.lost(), "seed {seed}");
        assert_eq!(p.errors(), Vec::<std::string::String>::new(), "seed {seed}");
        assert_eq!(p.ended_told(), 0);
    }
}

#[test]
fn a_failed_bring_up_after_reset_leaves_the_card_lost() {
    let p = MockPlatform::new(false, false);
    let card = card(&p);
    let free = &mut Token::root();
    assert!(card.fault(0));
    assert_eq!(
        block(&p, card.begin_reset(&p, free, async |_, _, _, _| ())),
        1
    );
    p.set_override_pfp_ver(Some(3189));
    let (reset, raised) = block(
        &p,
        card.finish_reset(&p, free, |_, _| panic!("published a failed card")),
    );
    assert!(reset);
    assert_eq!(raised.unwrap_err().kind, ErrorKind::UnsupportedHardware);
    assert!(card.lost());
    assert_eq!(
        block(&p, open(&p, &card)).err().unwrap().kind,
        ErrorKind::Lost
    );
}

#[test]
fn a_fence_page_is_given_back_only_once_the_card_is_off_it() {
    let end = |spoil: fn(&MockPlatform, &Card<Solo>)| {
        let p = MockPlatform::new(false, false);
        let card = card(&p);
        let free = &mut Token::root();
        let mut mine = block(&p, open(&p, &card)).unwrap();
        let root = mine.space().root_pd_addr() & !0xfff;
        let made = [Engine::Graphics, Engine::Video]
            .map(|engine| block(&p, queue(&p, &card, &mine, engine)).unwrap());
        let [(id, word), _] = made;
        let va = (card.graphics(free, &mine, id, |ring| ring.queue().fence_va())).unwrap();
        let sees = || p.gpu_sees_target(root, va, true);
        assert_eq!(sees(), Some(Target::Bus(word.page().device_addr)));
        spoil(&p, &card);
        let mut offs = Vec::new();
        block(&p, card.close(&p, free, &mine, |_, off, _| offs.push(off)));
        assert_eq!(sees().is_none(), offs[0], "let go while the gpu sees it");
        offs
    };
    assert_eq!(end(|_, _| ()), [true, true]);
    // The card ends with the first queue. It never wrote the second's word.
    let unremoved = |p: &MockPlatform, _: &Card<Solo>| {
        p.otherwise(Which::Next(What::Scheduler(MES_SCH_API_REMOVE_QUEUE)), 1);
    };
    assert_eq!(end(unremoved), [false, true]);
    assert_eq!(end(|_, card| assert!(card.fault(0))), [false, false]);
}

/// A client that touches what it does not hold loses its queues at the next
/// watch, however far their work has come, and no other client is told.
#[test]
fn a_fault_ends_its_client_and_no_other() {
    let p = MockPlatform::new(false, false);
    let card = card(&p);
    let free = &mut Token::root();
    let [bad, good] = [(); 2].map(|()| block(&p, open(&p, &card)).unwrap());
    let made = |open: &Open, engine| block(&p, queue(&p, &card, open, engine)).unwrap();
    let mine = [Engine::Graphics, Engine::Compute].map(|engine| made(&bad, engine));
    let (other, _) = made(&good, Engine::Graphics);

    p.hold_queues();
    let nowhere = IndirectBuffer {
        va: 1 << 46,
        dwords: 4,
    };
    card.submit(&p, free, &bad, mine[0].0, &[nowhere]).unwrap();
    let held = card.submit(&p, free, &good, other, &[]).unwrap();
    p.run_gpu();
    let mut irq = None;
    let hears = async |whole: Option<(&Whole, &mut Token<level::Whole>)>| {
        irq = whole.map(|(whole, _)| whole.irq_handler());
    };
    block(&p, card.look_still(&p, free, hears));
    let mut events = [IrqEvent::default(); 16];
    let drained = irq.unwrap().poll(&PlatformIrqIo(&p), &mut events);
    let blamed: Vec<u16> = (events[..drained.events].iter())
        .filter(|event| event.is_gfx_vm_fault())
        .map(|event| event.pasid)
        .collect();
    assert!(!blamed.is_empty(), "the card said nothing of the fault");
    for pasid in blamed {
        card.fault(pasid);
    }
    assert!(!card.lost());

    let watched = |open: &Open| {
        let mut gone = Vec::new();
        let forgot = |id, off, _: &mut _| gone.push((id, off));
        block(&p, card.watch(&p, &mut Token::root(), open, 0, forgot)).unwrap();
        gone
    };
    assert_eq!(watched(&good), []);
    assert_eq!(watched(&bad), mine.map(|(id, _)| (id, true)));
    assert!(mine.iter().all(|(_, fence)| fence.condemned()));
    block(&p, reached(&p, &card, &good, other, held));

    // It may begin again, and is not held to account twice.
    let (again, _) = made(&bad, Engine::Graphics);
    let seq = card.submit(&p, free, &bad, again, &[]).unwrap();
    p.run_gpu();
    assert_eq!(watched(&bad), []);
    block(&p, reached(&p, &card, &bad, again, seq));

    // What is heard of a client late is not its pasid's next owner's.
    let mut good = good;
    card.fault(good.space().pasid + 1);
    let mut next = block(&p, open(&p, &card)).unwrap();
    assert_eq!(next.space().pasid, good.space().pasid + 1);
    made(&next, Engine::Graphics);
    assert_eq!(watched(&next), []);
    for open in [&bad, &good, &next] {
        block(&p, card.close(&p, free, open, |_, off, _| assert!(off)));
    }
    assert!(!card.lost());
    assert_eq!(p.ended_told(), 0);
}

/// A client may go while its work is stuck: its queue comes off, its work
/// does not read as done, and the card goes on. Were the queue removed and
/// not reset first, the scheduler would find it stuck.
#[test]
fn a_stuck_queue_comes_off_as_its_client_goes() {
    let p = MockPlatform::new(false, false);
    let card = card(&p);
    let free = &mut Token::root();
    let [goes, stays] = [(); 2].map(|()| block(&p, open(&p, &card)).unwrap());
    let (id, fence) = block(&p, queue(&p, &card, &goes, Engine::Graphics)).unwrap();
    let (other, _) = block(&p, queue(&p, &card, &stays, Engine::Graphics)).unwrap();
    p.hold_queues();
    card.submit(&p, free, &goes, id, &[]).unwrap();
    block(&p, card.close(&p, free, &goes, |_, off, _| assert!(off)));
    assert!(fence.condemned());
    let seq = card.submit(&p, free, &stays, other, &[]).unwrap();
    p.run_gpu();
    block(&p, reached(&p, &card, &stays, other, seq));
    assert!(!card.lost());
}

/// More queues than the card has places for: those that wait for one are not
/// reset, and come off all the same.
#[test]
fn queues_past_the_cards_places_come_off() {
    for engine in [Engine::Graphics, Engine::Compute] {
        let p = MockPlatform::new(false, false);
        let card = card(&p);
        let free = &mut Token::root();
        let mine = block(&p, open(&p, &card)).unwrap();
        let made = [(); MAX_QUEUES].map(|()| block(&p, queue(&p, &card, &mine, engine)).unwrap());
        // The last made first, while those before it have the places.
        for (id, _) in made.into_iter().rev() {
            block(&p, card.destroy_queue(&p, free, &mine, id, |_, _| ())).unwrap();
        }
        block(&p, card.close(&p, free, &mine, |_, off, _| assert!(off)));
        assert!(!card.lost());
    }
}

/// The scheduler takes 2 s to say that a queue will not come off, as from a
/// cp that a fault halted. It is heard out: the card ends by its refusal,
/// not for its silence.
#[test]
fn a_scheduler_slow_to_refuse_is_heard_out() {
    let p = MockPlatform::new(false, false);
    let card = card(&p);
    let free = &mut Token::root();
    let mine = block(&p, open(&p, &card)).unwrap();
    let (id, _) = block(&p, queue(&p, &card, &mine, Engine::Graphics)).unwrap();
    let debug =
        async |whole: &Whole, _: &Parts<'_, Solo>, _: &mut _, _| whole.props().ips.reg_at(CP_DEBUG);
    let at = block(&p, card.ask(&p, free, Op::Look, debug)).unwrap();
    wreg32(&p, at, 0);
    let nowhere = IndirectBuffer {
        va: 1 << 46,
        dwords: 4,
    };
    card.submit(&p, free, &mine, id, &[nowhere]).unwrap();
    p.run_gpu();
    let destroyed = block(&p, card.destroy_queue(&p, free, &mine, id, |_, _| ()));
    assert_eq!(destroyed.unwrap_err().kind, ErrorKind::MesFailed);
    assert!(card.lost());
}

#[test]
fn a_hung_queue_not_given_up_keeps_its_fence_page() {
    let p = MockPlatform::new(false, false);
    let card = card(&p);
    p.hold_queues();
    let free = &mut Token::root();
    let mine = block(&p, open(&p, &card)).unwrap();
    let (id, _) = block(&p, queue(&p, &card, &mine, Engine::Graphics)).unwrap();
    card.submit(&p, free, &mine, id, &[]).unwrap();
    p.otherwise(Which::Next(What::Scheduler(MES_SCH_API_RESET)), 1);
    let mut told = Vec::new();
    let mut watch = |ms| {
        let forgot = |id, off, _: &mut _| told.push((id, off));
        block(&p, card.watch(&p, free, &mine, ms, forgot)).is_ok()
    };
    assert!(watch(0));
    assert!(!watch(HANG_MS));
    assert_eq!(told, [(id, false)]);
}

#[test]
fn a_video_queue_destroyed_is_told_of_no_job() {
    let p = MockPlatform::new(false, false);
    p.hold_queues();
    let card = card(&p);
    let free = &mut Token::root();
    let mine = block(&p, open(&p, &card)).unwrap();
    let [(first, gone), (second, word)] =
        [(); 2].map(|()| block(&p, queue(&p, &card, &mine, Engine::Video)).unwrap());
    card.submit(&p, free, &mine, first, &[]).unwrap();
    let seq = card.submit(&p, free, &mine, second, &[]).unwrap();
    let destroy = card.destroy_queue(&p, free, &mine, first, |off, _| assert!(off));
    step::drive(destroy, || {
        p.run_gpu();
        p.delay_us(20_000);
    })
    .unwrap();
    p.run_gpu();
    block(&p, reached(&p, &card, &mine, second, seq));
    assert_eq!((gone.read(), word.read()), (0, seq));
}

#[test]
fn a_reset_ends_what_was_made_before_it() {
    let p = MockPlatform::new(false, false);
    let card = card(&p);
    let old = block(&p, open(&p, &card)).unwrap();
    let (id, _) = block(&p, queue(&p, &card, &old, Engine::Graphics)).unwrap();
    let (video, _) = block(&p, queue(&p, &card, &old, Engine::Video)).unwrap();
    let free = &mut Token::root();
    let seq = card.submit(&p, free, &old, id, &[]).unwrap();
    block(&p, reached(&p, &card, &old, id, seq));
    assert!(!card.queue(free, &old, id).unwrap().ended);

    assert_eq!(
        block(&p, card.begin_reset(&p, free, async |_, _, _, _| ())),
        0
    );
    assert!(card.fault(0));
    assert!(!card.fault(0));
    let mut noted = false;
    let over = block(
        &p,
        card.begin_reset(&p, free, async |_, _, _, ended| noted = !ended),
    );
    assert!(noted, "the whole is shown as a fault ended it");
    assert_eq!((over, card.epoch()), (1, 2));
    let again = block(&p, card.begin_reset(&p, free, async |_, _, _, _| ()));
    assert_eq!(
        (again, card.epoch()),
        (0, 2),
        "a reset begun is not begun again"
    );

    for queue in [id, video] {
        let refused = card.submit(&p, free, &old, queue, &[]).unwrap_err();
        assert_eq!(refused.kind, ErrorKind::Lost);
        let told = card
            .queue(free, &old, queue)
            .expect("an ended queue is still told of");
        assert_eq!(told.submitted, if queue == id { seq } else { 0 });
        assert!(
            told.ended,
            "ended under its own lock, not by a flag read before it"
        );
    }
    let (reset, raised) = block(&p, card.finish_reset(&p, free, |_, _| ()));
    assert!(reset);
    raised.expect("bring-up after the reset");
    assert!(!card.lost());

    for queue in [id, video] {
        let refused = card.submit(&p, free, &old, queue, &[]).unwrap_err();
        assert_eq!(refused.kind, ErrorKind::Lost);
    }
    let entered = block(
        &p,
        card.enter(&p, free, Op::Map, &old, async |_, _, _, _| Ok(())),
    );
    assert_eq!(entered.unwrap_err().kind, ErrorKind::Lost);
    let mut forgotten = 0;
    block(&p, card.close(&p, free, &old, |_, _, _| forgotten += 1));
    assert_eq!(forgotten, 2);

    let new = block(&p, open(&p, &card)).unwrap();
    assert_eq!(new.epoch(), 2);
    let (id, _) = block(&p, queue(&p, &card, &new, Engine::Graphics)).unwrap();
    let seq = card.submit(&p, free, &new, id, &[]).unwrap();
    block(&p, reached(&p, &card, &new, id, seq));
    block(&p, card.close(&p, free, &new, |_, _, _| ()));
    assert!(block(&p, card.shut_down(&p, free)));
}

#[test]
fn pre_reset_open_refuses_submit_and_flush_after_slot_reuse() {
    let p = MockPlatform::new(false, false);
    let card = card(&p);
    let free = &mut Token::root();
    let old = block(&p, open(&p, &card)).unwrap();
    let (old_gfx, _) = block(&p, queue(&p, &card, &old, Engine::Graphics)).unwrap();
    let (old_vid, _) = block(&p, queue(&p, &card, &old, Engine::Video)).unwrap();
    card.flush_open_hdp(&p, free, &old).unwrap();

    // Fault alone, before begin_reset, already refuses submit and flush.
    assert!(card.fault(0));
    assert_eq!(
        card.submit(&p, free, &old, old_gfx, &[]).unwrap_err().kind,
        ErrorKind::Lost
    );
    assert_eq!(
        card.submit(&p, free, &old, old_vid, &[]).unwrap_err().kind,
        ErrorKind::Lost
    );
    assert_eq!(
        card.flush_open_hdp(&p, free, &old).unwrap_err().kind,
        ErrorKind::Lost
    );
    assert_eq!(card.check_open(&old).unwrap_err().kind, ErrorKind::Lost);

    assert_eq!(
        block(&p, card.begin_reset(&p, free, async |_, _, _, _| ())),
        1
    );
    let (reset, raised) = block(&p, card.finish_reset(&p, free, |_, _| ()));
    assert!(reset);
    raised.expect("bring-up after reset");
    assert!(!card.lost());

    // A fresh open claims the same queue slots on the new epoch.
    let fresh = block(&p, open(&p, &card)).unwrap();
    assert_eq!(fresh.epoch(), 2);
    let (new_gfx, _) = block(&p, queue(&p, &card, &fresh, Engine::Graphics)).unwrap();
    let (new_vid, _) = block(&p, queue(&p, &card, &fresh, Engine::Video)).unwrap();
    assert_eq!((new_gfx, new_vid), (old_gfx, old_vid));
    let before_gfx = card.queue(free, &fresh, new_gfx).unwrap().submitted;
    let before_vid = card.queue(free, &fresh, new_vid).unwrap().submitted;

    // The pre-reset open is still refused on every call, and never touches
    // the reused slots.
    assert_eq!(
        card.submit(&p, free, &old, old_gfx, &[]).unwrap_err().kind,
        ErrorKind::Lost
    );
    assert_eq!(
        card.submit(&p, free, &old, old_vid, &[]).unwrap_err().kind,
        ErrorKind::Lost
    );
    assert_eq!(
        card.flush_open_hdp(&p, free, &old).unwrap_err().kind,
        ErrorKind::Lost
    );
    assert_eq!(card.check_open(&old).unwrap_err().kind, ErrorKind::Lost);
    assert_eq!(
        block(&p, queue(&p, &card, &old, Engine::Graphics))
            .unwrap_err()
            .kind,
        ErrorKind::Lost
    );
    assert_eq!(
        card.queue(free, &fresh, new_gfx).unwrap().submitted,
        before_gfx
    );
    assert_eq!(
        card.queue(free, &fresh, new_vid).unwrap().submitted,
        before_vid
    );

    // The fresh open works cleanly.
    card.flush_open_hdp(&p, free, &fresh).unwrap();
    let seq = card.submit(&p, free, &fresh, new_gfx, &[]).unwrap();
    block(&p, reached(&p, &card, &fresh, new_gfx, seq));
    block(&p, card.close(&p, free, &old, |_, _, _| ()));
    block(&p, card.close(&p, free, &fresh, |_, _, _| ()));
    assert!(block(&p, card.shut_down(&p, free)));
}

#[test]
fn ended_device_refuses_gfx_submit() {
    use super::device::solo::Device;
    use super::pm4::Ring;

    let p = MockPlatform::new(false, false);
    let mut dev = Device::bring_up(p.clone()).unwrap();
    let mut space = dev.create_address_space().unwrap();
    let q = dev.create_gfx_queue(&mut space, 0).unwrap();
    let mut ring = Ring::new(q);
    assert!(dev.submit(&mut ring, &[]).is_ok());

    dev.halt().unwrap();
    assert!(dev.ended());
    assert_eq!(
        dev.submit(&mut ring, &[]).unwrap_err().kind,
        ErrorKind::Lost
    );

    dev.destroy_address_space(&mut space).unwrap();
    dev.shutdown().unwrap();
}

#[test]
fn compute_queue_runs_under_mes_below_graphics_priority() {
    use super::mes::v12_api_defs::{
        AMD_PRIORITY_LEVEL_LOW, AMD_PRIORITY_LEVEL_NORMAL, MES_QUEUE_TYPE_COMPUTE,
        MES_QUEUE_TYPE_GFX,
    };
    use super::pm4::{DmaCopy, IndirectBuffer, Pm4Builder, QueueKind};

    let p = MockPlatform::new(false, false);
    let card = card(&p);
    let mut root = Token::root();
    let free = &mut root;

    let gfx_open = block(&p, open(&p, &card)).unwrap();
    let comp_open = block(&p, open(&p, &card)).unwrap();
    let (gfx_id, gfx_word) = block(&p, queue(&p, &card, &gfx_open, Engine::Graphics)).unwrap();
    let (comp_id, comp_word) = block(&p, queue(&p, &card, &comp_open, Engine::Compute)).unwrap();

    let queues = p.user_queues();
    assert_eq!(queues.len(), 2);
    let gfx_q = queues
        .iter()
        .find(|q| q.qtype == MES_QUEUE_TYPE_GFX)
        .expect("graphics queue registered with MES");
    let comp_q = queues
        .iter()
        .find(|q| q.qtype == MES_QUEUE_TYPE_COMPUTE)
        .expect("compute queue registered with MES");
    assert_eq!(gfx_q.global_prio, AMD_PRIORITY_LEVEL_NORMAL);
    assert_eq!(gfx_q.inprocess_prio, AMD_PRIORITY_LEVEL_NORMAL);
    assert_eq!(comp_q.global_prio, AMD_PRIORITY_LEVEL_LOW);
    assert_eq!(comp_q.inprocess_prio, AMD_PRIORITY_LEVEL_LOW);
    assert!(comp_q.global_prio < gfx_q.global_prio);
    assert_ne!(comp_q.doorbell_dword, gfx_q.doorbell_dword);

    let block_c = block(&p, block_of(&p, &card)).unwrap();
    let va_c = block(
        &p,
        card.enter(
            &p,
            free,
            Op::Map,
            &comp_open,
            async |whole, _, held, room| {
                whole
                    .map(&p, held, &mut room.space, &[block_c], MemType::Nc)
                    .await
            },
        ),
    )
    .unwrap();
    let dst_va = va_c + 0x1000;
    let copy_va = va_c + 0x2000;
    let ts_va = va_c + 0x3000;
    let mut words = [0u32; 128];
    let mut b = Pm4Builder::new(&mut words);
    b.write_data(dst_va, &[0x1122_3344, 0x5566_7788], true)
        .unwrap();
    b.mec_barrier(Pm4Builder::LANE_CACHES).unwrap();
    b.cp_dma_for(
        QueueKind::Compute,
        [DmaCopy {
            dst: copy_va,
            src: dst_va,
            bytes: 8,
            fill: false,
        }],
    )
    .unwrap();
    b.mec_barrier(Pm4Builder::EVERY_CACHE).unwrap();
    b.write_timestamp(ts_va).unwrap();
    let dwords = b.dwords().len() as u32;
    p.vram_write_dwords(block_c.at(0), b.dwords());
    card.flush_open_hdp(&p, free, &comp_open).unwrap();

    let comp_seq = card
        .submit(
            &p,
            free,
            &comp_open,
            comp_id,
            &[IndirectBuffer { va: va_c, dwords }],
        )
        .unwrap();
    let gfx_seq = card.submit(&p, free, &gfx_open, gfx_id, &[]).unwrap();
    block(&p, reached(&p, &card, &comp_open, comp_id, comp_seq));
    block(&p, reached(&p, &card, &gfx_open, gfx_id, gfx_seq));

    assert_eq!(p.vram_read32(block_c.at(0x2000)), 0x1122_3344);
    assert_eq!(p.vram_read32(block_c.at(0x2004)), 0x5566_7788);
    assert!(p.vram_read64(block_c.at(0x3000)) > 0);
    p.assert_never_violated();

    p.hold_queues();
    let _stuck = card.submit(&p, free, &comp_open, comp_id, &[]).unwrap();
    let mut forgotten = Vec::new();
    let _ = block(
        &p,
        card.watch(&p, free, &comp_open, 0, |id, _, _| forgotten.push(id)),
    )
    .unwrap();
    let _ = block(
        &p,
        card.watch(&p, free, &comp_open, HANG_MS, |id, _, _| forgotten.push(id)),
    )
    .unwrap();
    assert_eq!(forgotten.as_slice(), &[comp_id]);
    assert!(
        p.user_queues()
            .iter()
            .any(|q| q.qtype == MES_QUEUE_TYPE_COMPUTE && q.reset && !q.active)
    );
    let gfx_seq2 = card.submit(&p, free, &gfx_open, gfx_id, &[]).unwrap();
    p.run_gpu();
    block(&p, reached(&p, &card, &gfx_open, gfx_id, gfx_seq2));

    block(
        &p,
        card.enter(
            &p,
            free,
            Op::Unmap,
            &comp_open,
            async |whole, door, held, room| {
                whole.unmap(&p, held, door, &mut room.space, va_c, 1).await
            },
        ),
    )
    .unwrap();
    block(&p, give_back(&p, &card, block_c)).unwrap();
    block(&p, card.close(&p, free, &comp_open, |_, _, _| ()));
    block(&p, card.close(&p, free, &gfx_open, |_, _, _| ()));
    for word in [comp_word, gfx_word] {
        p.dma_free(word.page());
    }
    assert!(block(&p, card.shut_down(&p, free)));
    p.assert_never_violated();
}
