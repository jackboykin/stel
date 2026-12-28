use std::boxed::Box;
use std::vec::Vec;

use super::card::{Card, Open, Parts, Room, level};
use super::device::Whole;
use super::error::{Error, ErrorKind};
use super::iface::{Blocks, Engine, Interface, MAX_QUEUES, Memory, MemoryKind, Queue};
use super::ledger::Op;
use super::mem::{BLOCK_SIZE, PAGES_PER_BLOCK, VramBlock};
use super::platform::{DmaBuf, FenceWord, Host, LogLevel, block};
use super::pm4::{GFX_RING_BYTES, IndirectBuffer};
use super::props::DeviceProps;
use super::step;
use super::sync::{Free, Solo, Token, enter};
use super::vm::{BusRun, MemType, PagePerms};

const RING_FULL_WAIT_NS: u64 = 5_000_000_000;

#[derive(Clone, Copy)]
struct Word {
    fence: FenceWord,
    hung: Option<bool>,
}

pub struct Local<P: Host> {
    p: P,
    card: Box<Card<Solo>>,
    open: Box<Open>,
    props: DeviceProps,
    words: [Option<Word>; MAX_QUEUES],
    /// Pages the card may still write until it is reset.
    stuck: Vec<DmaBuf>,
}

fn no_queue(id: u32) -> Error {
    ErrorKind::InvalidArgument.at("queue id", 0u8, id)
}

impl<P: Host> Local<P> {
    pub fn open(mut p: P) -> Result<Self, Error> {
        let card = Card::boxed();
        let mut props = DeviceProps::new();
        let open = enter(&mut p, |p, free| {
            block(p, async {
                (card.bring_up(p, free, |whole, _| props = *whole.props())).await?;
                let open = card.open_boxed(p, free).await;
                if open.is_err() {
                    card.shut_down(p, free).await;
                }
                open
            })
        })?;
        Ok(Self {
            p,
            card,
            open,
            props,
            words: [None; MAX_QUEUES],
            stuck: Vec::new(),
        })
    }

    pub fn close(self) -> Result<P, Error> {
        let Self {
            mut p,
            card,
            open,
            words,
            stuck,
            ..
        } = self;
        let mut kept = 0;
        let down = enter(&mut p, |p, free| {
            block(p, async {
                (card.close(p, free, &open, |_, off, _| kept += usize::from(!off))).await;
                card.shut_down(p, free).await
            })
        });
        let words = words.into_iter().flatten().map(|word| word.fence.page());
        words.chain(stuck).for_each(|page| p.dma_free(page));
        match down && kept == 0 {
            true => Ok(p),
            false => Err(ErrorKind::ResetFailed.at("queues the card kept as it closed", 0u8, kept)),
        }
    }

    pub const fn platform(&self) -> &P {
        &self.p
    }

    fn run<T>(
        &mut self,
        task: impl AsyncFnOnce(&P, &Card<Solo>, &Open, &mut Token<Free>) -> T,
    ) -> T {
        let Self { p, card, open, .. } = self;
        enter(p, |p, free| block(p, task(p, card, open, free)))
    }

    pub(crate) fn ask<T>(
        &mut self,
        op: Op,
        f: impl AsyncFnOnce(
            &P,
            &Whole<Solo>,
            &Parts<'_, Solo>,
            &mut Token<level::Whole>,
            &mut Room,
        ) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.run(async |p, card, open, free| {
            (card.enter(p, free, op, open, async |whole, door, held, room| {
                f(p, whole, door, held, room).await
            }))
            .await
        })
    }

    pub(crate) fn watch_video(&mut self, elapsed_ms: u32) -> Result<bool, Error> {
        self.ask(Op::Watch, async |p, whole, door, held, _| {
            whole.watch_video(p, held, door, elapsed_ms).await
        })
    }

    pub fn block_at(&mut self, va: u64) -> Result<Option<VramBlock>, Error> {
        self.ask(Op::Show, async |p, _, _, _, room| {
            room.space.mapped_block(p, va)
        })
    }

    pub fn read_ring(&mut self, queue: &Queue, dst: &mut [u8]) -> Result<(), Error> {
        if dst.len() != GFX_RING_BYTES as usize {
            return Err(ErrorKind::InvalidArgument
                .at("ring dump byte length", 0u8, dst.len())
                .want(GFX_RING_BYTES));
        }
        let id = queue.id;
        self.run(async |p, card, open, free| {
            card.graphics(free, open, id, |ring| {
                p.vram_read_bytes(ring.queue().ring_dword(0), dst);
            })
        })
        .ok_or(no_queue(id))
    }

    fn word(&mut self, id: u32) -> Result<&mut Word, Error> {
        let word = self.words.get_mut(id as usize).and_then(Option::as_mut);
        word.ok_or(no_queue(id))
    }

    fn sound(&mut self, id: u32) -> Result<(), Error> {
        match self.word(id)?.hung {
            Some(_) => Err(ErrorKind::QueueTimeout.at("a queue that hung", 0u8, id)),
            None => Ok(()),
        }
    }

    pub fn try_submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        self.sound(queue.id)?;
        self.run(async |p, card, open, free| card.submit(p, free, open, queue.id, ibs))
    }

    fn watch(&mut self, elapsed_ms: u32) -> Result<(), Error> {
        let mut hung = [None; MAX_QUEUES];
        let watched = self.run(async |p, card, open, free| {
            let forgot = |id: u32, off, _: &mut Token<_>| hung[id as usize] = Some(off);
            card.watch(p, free, open, elapsed_ms, forgot).await
        });
        for (word, hung) in self.words.iter_mut().zip(hung) {
            if let Some(word) = word {
                word.hung = word.hung.or(hung);
            }
        }
        watched.map(drop)
    }

    fn view(&mut self, va: u64, blocks: usize) -> Result<*mut u8, Error> {
        self.ask(Op::Alloc, async |p, _, _, _, room| {
            let view = p.vram_view(blocks)?;
            for i in 0..blocks {
                let at = va + (i as u64) * BLOCK_SIZE;
                let shown = (room.space)
                    .mapped_block(p, at)?
                    .ok_or(ErrorKind::InvalidArgument.at("mapped block at va", at, 0u8))
                    .and_then(|b| p.vram_view_block(view, i, b.offset()));
                if let Err(e) = shown {
                    p.vram_unview(view, blocks);
                    return Err(e);
                }
            }
            Ok(view)
        })
    }

    fn unmap_and_free(&mut self, va: u64, blocks: u32) -> Result<(), Error> {
        self.ask(Op::Free, async |p, whole, door, held, room| {
            (whole.unmap_and_free(p, held, door, &mut room.space, va, blocks)).await
        })
    }

    fn alloc_host(&mut self, blocks: u64, mtype: MemType) -> Result<Memory, Error> {
        let refused = |what| ErrorKind::OutOfMemory.at(what, blocks, 0u8);
        let bytes = (blocks.checked_mul(BLOCK_SIZE))
            .and_then(|b| usize::try_from(b).ok())
            .ok_or(refused("host allocation blocks"))?;
        let pages = u32::try_from(blocks.saturating_mul(PAGES_PER_BLOCK as u64))
            .map_err(|_| refused("host allocation pages"))?;
        let dma = block(&self.p, self.p.dma_alloc(bytes, BLOCK_SIZE as usize))?;
        let runs = [BusRun::new(dma.device_addr, pages)];
        let mapped = self.ask(Op::Alloc, async |p, whole, _, held, room| {
            (whole.map_bus(p, held, &mut room.space, &runs, PagePerms::Rwx, mtype)).await
        });
        match mapped {
            Ok(va) => Ok(Memory {
                va,
                bytes: dma.size as u64,
                cpu: dma.cpu_ptr,
                handle: dma.device_addr,
                kind: MemoryKind::Host,
            }),
            Err(e) => {
                self.p.dma_free(dma);
                Err(e)
            }
        }
    }
}

impl<P: Host> Interface for Local<P> {
    fn props(&self) -> &DeviceProps {
        &self.props
    }

    fn free_vram(&mut self) -> u64 {
        let free = self.ask(Op::Show, async |_, whole, _, held, _| {
            Ok(whole.free_vram_bytes(held))
        });
        free.unwrap_or(0)
    }

    fn alloc(&mut self, bytes: u64, placed: Blocks, mtype: MemType) -> Result<Memory, Error> {
        let blocks = bytes.div_ceil(BLOCK_SIZE).max(1);
        if placed == Blocks::Host {
            return self.alloc_host(blocks, mtype);
        }
        let adjacent = placed == Blocks::Adjacent;
        let va = self.ask(Op::Alloc, async |p, whole, _, held, room| {
            let space = &mut room.space;
            (whole.alloc_and_map(p, held, space, blocks as u32, adjacent, mtype)).await
        })?;
        match self.view(va, blocks as usize) {
            Ok(cpu) => Ok(Memory {
                va,
                bytes: blocks * BLOCK_SIZE,
                cpu,
                handle: va,
                kind: MemoryKind::Vram,
            }),
            Err(e) => {
                if let Err(u) = self.unmap_and_free(va, blocks as u32) {
                    self.p.log(
                        LogLevel::Error,
                        format_args!("unmapping {va:#x} after its view failed: {u}"),
                    );
                }
                Err(e)
            }
        }
    }

    fn free(&mut self, mem: Memory) -> Result<(), Error> {
        let blocks = mem.bytes.div_ceil(BLOCK_SIZE).max(1) as u32;
        match mem.kind {
            MemoryKind::Host => {
                self.ask(Op::Free, async |p, whole, door, held, room| {
                    (whole.unmap(p, held, door, &mut room.space, mem.va, blocks)).await
                })?;
                self.p.dma_free(DmaBuf {
                    cpu_ptr: mem.cpu,
                    device_addr: mem.handle,
                    size: mem.bytes as usize,
                });
                Ok(())
            }
            MemoryKind::Vram => {
                self.p.vram_unview(mem.cpu, blocks as usize);
                self.unmap_and_free(mem.va, blocks)
            }
        }
    }

    fn create_queue(&mut self, engine: Engine) -> Result<Queue, Error> {
        let fence = block(&self.p, FenceWord::alloc(&self.p))?;
        let made = self.run(async |p, card, open, free| {
            (card.create_queue(p, free, open, engine, fence, |_, _| ())).await
        });
        let id = match made {
            Ok(id) => id,
            Err(e) => {
                match self.card.lost() {
                    true => self.stuck.push(fence.page()),
                    false => self.p.dma_free(fence.page()),
                }
                return Err(e);
            }
        };
        let word = Word { fence, hung: None };
        let slot = self.words.get_mut(id as usize).ok_or(no_queue(id))?;
        (self.stuck).extend(slot.replace(word).map(|old| old.fence.page()));
        // SAFETY: the word's page is live until `destroy_queue`.
        Ok(unsafe { Queue::from_raw(id, fence.page().cpu_ptr.cast()) })
    }

    fn destroy_queue(&mut self, queue: Queue) -> Result<(), Error> {
        let Word { fence, hung } = *self.word(queue.id)?;
        let ended = match hung {
            Some(true) => Ok(()),
            Some(false) => Err(ErrorKind::Lost.at("a queue the card let go of", 0u8, queue.id)),
            None => self.run(async |p, card, open, free| {
                (card.destroy_queue(p, free, open, queue.id, |_, _| ())).await
            }),
        };
        self.words[queue.id as usize] = None;
        match ended {
            Ok(()) => self.p.dma_free(fence.page()),
            Err(_) => self.stuck.push(fence.page()),
        }
        ended
    }

    fn submit(&mut self, queue: &Queue, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        loop {
            match self.try_submit(queue, ibs) {
                Err(e) if e.kind == ErrorKind::QueueFull => {
                    let next = queue.completed().saturating_add(1);
                    if !self.wait(queue, next, RING_FULL_WAIT_NS)? {
                        return Err(e);
                    }
                }
                submitted => return submitted,
            }
        }
    }

    fn wait(&mut self, queue: &Queue, value: u64, timeout_ns: u64) -> Result<bool, Error> {
        // The fence word lives in the process's writable queue page, so a
        // process's own indirect buffers can forge it. It speaks only for that
        // process's work; the core never trusts it for memory reclamation or
        // cross-process isolation.
        self.sound(queue.id)?;
        let at = self.run(async |_, card, open, free| card.queue(free, open, queue.id))?;
        if value > at.submitted {
            return Err(ErrorKind::InvalidArgument
                .at("wait seq submitted", 0u8, value)
                .want(at.submitted));
        }
        // There are no interrupts under this host: poll every 20 us and check
        // for hung queues every millisecond.
        for _ in 0..timeout_ns.div_ceil(1_000_000) {
            for _ in 0..50 {
                if at.video {
                    self.run(async |p, card, _, free| card.pump(p, free).await)?;
                }
                if queue.completed() >= value {
                    return Ok(true);
                }
                block(&self.p, step::pause_us(&self.p, 20));
            }
            if at.video {
                self.watch_video(1)?;
            }
            self.watch(1)?;
            self.sound(queue.id)?;
        }
        Ok(queue.completed() >= value)
    }

    fn flush_hdp(&mut self) -> Result<(), Error> {
        self.run(async |p, card, open, free| card.flush_open_hdp(p, free, open))
    }
}
