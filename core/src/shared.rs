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
use super::iface::Engine;
use super::ledger::Op;
use super::mem::VramBlock;
use super::mock::{MockPlatform, draw};
use super::platform::{Host, Platform, block};
use super::step::{self, Resume};
use super::sync::{Solo, Token};
use super::vm::MemType;

type Task<'a> = Pin<Box<dyn Future<Output = ()> + 'a>>;

fn card(p: &MockPlatform) -> Box<Card<Solo>> {
    let card = Card::boxed();
    block(p, card.bring_up(p, &mut Token::root(), |_| ())).expect("bring-up");
    card
}

async fn open(p: &MockPlatform, card: &Card<Solo>) -> Result<Box<Open<()>>, Error> {
    card.open_boxed(p, &mut Token::root(), ()).await
}

async fn block_of(p: &MockPlatform, card: &Card<Solo>) -> Result<VramBlock, Error> {
    card.ask(p, &mut Token::root(), Op::Alloc, async |whole, _, _| {
        let mut blocks = [VramBlock(0)];
        whole.alloc_blocks(&mut blocks, false)?;
        Ok(blocks[0])
    })
    .await
}

async fn give_back(p: &MockPlatform, card: &Card<Solo>, block: VramBlock) {
    card.ask(p, &mut Token::root(), Op::Free, async |whole, _, _| {
        whole.free_blocks(&[block]);
        Ok(())
    })
    .await
    .expect("blocks given back");
}

async fn queue(
    p: &MockPlatform,
    card: &Card<Solo>,
    open: &Open<()>,
    engine: Engine,
) -> Result<(u32, VramBlock), Error> {
    let block = block_of(p, card).await?;
    let id = card
        .create_queue(p, &mut Token::root(), open, engine, block, |_, _| ())
        .await?;
    Ok((id, block))
}

/// Step `tasks` in the order `seed` draws. The card's clock moves on
/// to wherever the task last stepped asked to rest until.
fn play<'a>(p: &MockPlatform, seed: u64, tasks: Vec<Task<'a>>) {
    let mut step = 0;
    step::interleave(tasks, |_| {
        let at = p.resume().take();
        let left = at.saturating_sub(p.now_us());
        if at != Resume::CHANGE && left != 0 {
            p.delay_us(left as u32);
        }
        step += 1;
        draw(seed, "card", step) as usize
    });
}

async fn reached(p: &MockPlatform, card: &Card<Solo>, open: &Open<()>, id: u32, seq: u64) {
    let at = card.queue(&mut Token::root(), open, id).expect("queue");
    for _ in 0..100_000 {
        if p.vram_read64(at.fence) >= seq {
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
            let said = (card.enter(&p, &mut Token::root(), Op::Map, &asks, async |_, _, _| {
                talking.set(true);
                for _ in 0..50 {
                    step::pause_us(&p, 100).await;
                }
                talking.set(false);
                Ok(())
            }))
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
            let free = (card.ask(&p, &mut Token::root(), Op::Look, async |whole, _, _| {
                assert!(!talking.get(), "seed {seed}: two had the turn");
                Ok(whole.free_vram_bytes())
            }))
            .await;
            answered.set(free.expect("an answer"));
        });
        play(&p, seed, Vec::from([talk, submit, ask]));

        assert_ne!(landed.get(), 0);
        assert_ne!(answered.get(), 0);
        block(&p, reached(&p, &card, &submits, id, landed.get()));
        block(&p, card.close(&p, &mut Token::root(), &submits, |_, _| ()));
        block(&p, card.close(&p, &mut Token::root(), &asks, |_, _| ()));
        block(&p, give_back(&p, &card, ring));
        assert!(!card.lost());
        assert_eq!(p.errors(), Vec::<std::string::String>::new());
    }
}

/// Clients that each open, map, queue, submit, wait, unmap and close,
/// stepped in every order a seed draws: each sees its own work through,
/// and the card is left with all it began with.
#[test]
fn clients_in_any_order_each_see_their_work_through() {
    for seed in 0..48u64 {
        let p = MockPlatform::new(false, false);
        let card = card(&p);
        let free_at_first = block(
            &p,
            card.ask(&p, &mut Token::root(), Op::Look, async |whole, _, _| {
                Ok(whole.free_vram_bytes())
            }),
        )
        .unwrap();
        let client = async |n: u64| {
            let open = open(&p, &card).await.expect("open");
            let engine = match draw(seed, "engine", n) % 3 {
                0 => Engine::Video,
                _ => Engine::Graphics,
            };
            let (id, ring) = queue(&p, &card, &open, engine).await.expect("queue");
            let mem = block_of(&p, &card).await.expect("block");
            let va = (card.enter(
                &p,
                &mut Token::root(),
                Op::Map,
                &open,
                async |whole, v, room| whole.map(&p, v, &mut room.space, &[mem], MemType::Nc).await,
            ))
            .await
            .expect("map");
            let mut last = 0;
            for _ in 0..1 + draw(seed, "submits", n) % 4 {
                let seq = loop {
                    match card.submit(&p, &mut Token::root(), &open, id, &[]) {
                        Err(e) if e.kind == ErrorKind::QueueFull => {
                            reached(&p, &card, &open, id, last).await;
                        }
                        seq => break seq.expect("submit"),
                    }
                };
                assert!(seq > last, "seed {seed}: numbers go up");
                last = seq;
                step::rest(&p, 0).await;
            }
            reached(&p, &card, &open, id, last).await;
            (card.enter(
                &p,
                &mut Token::root(),
                Op::Unmap,
                &open,
                async |whole, v, room| whole.unmap(&p, v, &mut room.space, va, 1).await,
            ))
            .await
            .expect("unmap");
            let mut forgotten = 0;
            card.close(&p, &mut Token::root(), &open, |_, _| forgotten += 1)
                .await;
            assert_eq!(forgotten, 1, "seed {seed}: the open's one queue");
            give_back(&p, &card, ring).await;
            give_back(&p, &card, mem).await;
        };
        let tasks: Vec<Task<'_>> = (0..4).map(|n| Box::pin(client(n)) as Task<'_>).collect();
        play(&p, seed, tasks);
        // The video block is powered down once it has stood idle.
        let idle = async |whole: &mut Whole, v: &mut Parts<'_, level::Whole, Solo>, _| {
            whole.watch_video(&p, v, 1000).await
        };
        while block(&p, card.ask(&p, &mut Token::root(), Op::Watch, idle)).unwrap() {}

        let free_at_last = block(
            &p,
            card.ask(&p, &mut Token::root(), Op::Look, async |whole, _, _| {
                Ok(whole.free_vram_bytes())
            }),
        )
        .unwrap();
        assert_eq!(free_at_last, free_at_first, "seed {seed}");
        assert!(!card.lost(), "seed {seed}");
        assert_eq!(p.errors(), Vec::<std::string::String>::new(), "seed {seed}");
        assert_eq!(p.ended_told(), 0);
    }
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

    assert_eq!(block(&p, card.begin_reset(&p, free, |_, _| ())), 0);
    assert!(card.fault());
    assert!(!card.fault());
    let mut noted = false;
    let over = block(&p, card.begin_reset(&p, free, |_, ended| noted = !ended));
    assert!(noted, "the whole is shown as a fault ended it");
    assert_eq!((over, card.epoch()), (1, 2));
    let again = block(&p, card.begin_reset(&p, free, |_, _| ()));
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
    let (reset, raised) = block(&p, card.finish_reset(&p, free, |_| ()));
    assert!(reset);
    raised.expect("bring-up after the reset");
    assert!(!card.lost());

    for queue in [id, video] {
        let refused = card.submit(&p, free, &old, queue, &[]).unwrap_err();
        assert_eq!(refused.kind, ErrorKind::Lost);
    }
    let entered = block(
        &p,
        card.enter(&p, free, Op::Map, &old, async |_, _, _| Ok(())),
    );
    assert_eq!(entered.unwrap_err().kind, ErrorKind::Lost);
    let mut forgotten = 0;
    block(&p, card.close(&p, free, &old, |_, _| forgotten += 1));
    assert_eq!(forgotten, 2);

    let new = block(&p, open(&p, &card)).unwrap();
    assert_eq!(new.epoch(), 2);
    let (id, _) = block(&p, queue(&p, &card, &new, Engine::Graphics)).unwrap();
    let seq = card.submit(&p, free, &new, id, &[]).unwrap();
    block(&p, reached(&p, &card, &new, id, seq));
    block(&p, card.close(&p, free, &new, |_, _| ()));
    assert!(block(&p, card.shut_down(&p, free)));
}
