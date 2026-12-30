use std::boxed::Box;
use std::vec::Vec;

use super::super::platform::{Host, block};
use super::super::pm4::QueueKind;
use super::super::sync::{Free, Solo, enter};
use super::*;

type Video = Lock<level::Part, VideoRing, Solo>;

pub(crate) struct Device<P: Host> {
    platform: P,
    whole: Box<Whole>,
    video: Video,
    /// Fence pages the card may write until it is reset.
    stuck: Vec<DmaBuf>,
}

impl<P: Host> Device<P> {
    pub(crate) fn bring_up(platform: P) -> Result<Self, Error> {
        let whole = block(&platform, Whole::boxed(&platform))?;
        Ok(Self {
            platform,
            whole,
            video: Lock::new(VideoRing::new()),
            stuck: Vec::new(),
        })
    }

    fn run<T>(&mut self, task: impl AsyncFnOnce(&P, &Whole, &Video, &mut Token<Free>) -> T) -> T {
        let Self {
            platform,
            whole,
            video,
            ..
        } = self;
        enter(platform, |p, free| block(p, task(p, whole, video, free)))
    }

    pub(crate) fn props(&self) -> &DeviceProps {
        self.whole.props()
    }

    pub(crate) fn platform(&self) -> &P {
        &self.platform
    }

    pub(crate) fn free_vram_bytes(&mut self) -> u64 {
        self.run(async |_, whole, _, free| whole.free_vram_bytes(free))
    }

    pub(crate) fn found(&self) -> Found {
        self.whole.found()
    }

    pub(crate) fn flush_hdp(&self) {
        self.whole.flush_hdp(&self.platform);
    }

    pub(crate) fn display(&mut self) -> Showing {
        self.run(async |p, whole, _, free| whole.display(p, free).await)
    }

    pub(crate) fn flip(&mut self, scanout: Scanout) -> Result<(), Error> {
        let pipe = self.pipe()?;
        pipe.flip(&self.platform, &self.whole.props().ips, scanout)
    }

    pub(crate) fn cursor(&mut self, at: Option<CursorAt>) -> Result<(), Error> {
        let pipe = self.pipe()?;
        pipe.cursor(&self.platform, &self.whole.props().ips, at)
    }

    pub(crate) fn shows(&mut self, vram_offset: u64) -> Result<bool, Error> {
        let pipe = self.pipe()?;
        pipe.shows(self.whole.core.bus(&self.platform), vram_offset)
    }

    pub(crate) fn edid(&mut self, into: &mut [u8]) -> Result<usize, Error> {
        self.run(async |p, whole, _, free| whole.edid(p, free, into).await)
    }

    pub(crate) fn takes(&mut self, mode: &Mode) -> Result<(), Error> {
        self.run(async |p, whole, _, free| whole.takes(p, free, mode).await)
    }

    pub(crate) fn settle_display(
        &mut self,
        shown: Option<(&Mode, Scanout)>,
    ) -> Result<bool, Error> {
        self.run(async |p, whole, _, free| whole.settle_display(p, free, shown).await.0)
    }

    pub(crate) fn has_monitor(&mut self) -> Result<bool, Error> {
        self.run(async |p, whole, _, free| whole.has_monitor(p, free).await)
    }

    pub(crate) fn display_connector(&mut self) -> Result<usize, Error> {
        let core = &mut self.whole.core;
        let route = core.screen.get_mut().route()?;
        core.display_connector(route)
    }

    pub(crate) fn submit(&self, ring: &mut Ring, ibs: &[IndirectBuffer]) -> Result<u64, Error> {
        self.whole.submit(&self.platform, ring, ibs)
    }

    pub(crate) fn ensure_video(&mut self) -> Result<(), Error> {
        self.run(async |p, whole, v, free| whole.ensure_video(p, free, v).await)
    }

    pub(crate) fn start_micro(&mut self) -> Result<(), Error> {
        self.run(async |p, whole, _, free| whole.start_micro(p, free).await)
    }

    pub(crate) fn stop_micro(&mut self) -> Result<(), Error> {
        self.run(async |p, whole, _, free| whole.stop_micro(p, free).await)
    }

    pub(crate) fn probe_micro(&mut self) -> Result<Probe, Error> {
        self.run(async |p, whole, _, free| whole.probe_micro(p, free).await)
    }

    fn on_page<Q>(
        &mut self,
        make: impl FnOnce(&mut Self, FenceWord) -> Result<Q, Error>,
    ) -> Result<Q, Error> {
        self.whole.live()?;
        let fence = block(&self.platform, FenceWord::alloc(&self.platform))?;
        let made = make(self, fence);
        if made.is_err() {
            self.let_go(fence, !self.ended());
        }
        made
    }

    fn let_go(&mut self, fence: FenceWord, off: bool) {
        match off {
            true => self.platform.dma_free(fence.page()),
            false => self.stuck.push(fence.page()),
        }
    }

    pub(crate) fn create_video_queue(
        &mut self,
        space: &mut AddressSpace,
    ) -> Result<VideoQueue, Error> {
        self.on_page(|dev, fence| {
            dev.run(async |p, whole, v, free| {
                (whole.create_video_queue(p, free, v, space, fence)).await
            })
        })
    }

    pub(crate) fn submit_video(
        &mut self,
        queue: &mut VideoQueue,
        ibs: &[IndirectBuffer],
    ) -> Result<u64, Error> {
        self.run(async |p, whole, v, free| {
            whole.live()?;
            v.ring(free, |ring| queue.submit(p, ring, ibs))
        })
    }

    pub(crate) fn pump_video(&mut self) -> Result<bool, Error> {
        self.run(async |p, whole, v, free| whole.pump_video(p, free, v).await)
    }

    pub(crate) fn watch_video(&mut self, elapsed_ms: u32) -> Result<bool, Error> {
        self.run(async |p, whole, v, free| whole.watch_video(p, free, v, elapsed_ms).await)
    }

    pub(crate) fn video_hung(&mut self, queue: &VideoQueue) -> bool {
        self.run(async |_, _, v, free| v.ring(free, |ring| ring.hung(queue.fence)))
    }

    #[cfg(test)]
    pub(crate) fn video_hung_report(&mut self, hung: Hung) -> Result<bool, Error> {
        self.run(async |p, whole, v, free| whole.video_hung(p, free, v, hung).await)
    }

    pub(crate) fn irq_handler(&self) -> IrqHandler {
        self.whole.irq_handler()
    }

    pub(crate) fn aux(&mut self, index: usize) -> Result<impl Channel + '_, Error> {
        block(&self.platform, self.whole.aux(&self.platform, index))
    }

    pub(crate) fn phy_stands(&self, index: usize) -> Result<bool, Error> {
        self.whole.phy_stands(&self.platform, index)
    }

    pub(crate) fn scan(&mut self) -> Option<Scan> {
        self.display().scan
    }

    pub(crate) fn plugs(&self) -> Plugs {
        self.whole.plugs()
    }

    pub(crate) fn ended(&self) -> bool {
        self.whole.ended()
    }

    pub(crate) fn state(&mut self) -> State {
        self.run(async |p, whole, v, free| whole.state(p, free, v).await)
    }

    pub(crate) fn alloc_and_map(
        &mut self,
        space: &mut AddressSpace,
        count: u32,
        contiguous: bool,
        mtype: MemType,
    ) -> Result<u64, Error> {
        self.run(async |p, whole, _, free| {
            (whole.alloc_and_map(p, free, space, count, contiguous, mtype)).await
        })
    }

    pub(crate) fn unmap_and_free(
        &mut self,
        space: &mut AddressSpace,
        va: u64,
        count: u32,
    ) -> Result<(), Error> {
        self.run(async |p, whole, v, free| {
            (whole.unmap_and_free(p, free, v, space, va, count)).await
        })
    }

    pub(crate) fn alloc_blocks(
        &mut self,
        out: &mut [VramBlock],
        contiguous: bool,
    ) -> Result<(), Error> {
        self.run(async |_, whole, _, free| whole.alloc_blocks(free, out, contiguous))
    }

    pub(crate) fn free_blocks(&mut self, blocks: &[VramBlock]) {
        self.run(async |_, whole, _, free| whole.free_blocks(free, blocks));
    }

    pub(crate) fn map(
        &mut self,
        space: &mut AddressSpace,
        blocks: &[VramBlock],
        mtype: MemType,
    ) -> Result<u64, Error> {
        self.run(async |p, whole, _, free| whole.map(p, free, space, blocks, mtype).await)
    }

    pub(crate) fn map_bus(
        &mut self,
        space: &mut AddressSpace,
        runs: &[BusRun],
        perms: PagePerms,
        mtype: MemType,
    ) -> Result<u64, Error> {
        self.run(async |p, whole, _, free| {
            (whole.map_bus(p, free, space, runs, perms, mtype)).await
        })
    }

    pub(crate) fn unmap(
        &mut self,
        space: &mut AddressSpace,
        va: u64,
        count: u32,
    ) -> Result<(), Error> {
        self.run(async |p, whole, v, free| whole.unmap(p, free, v, space, va, count).await)
    }

    pub(crate) fn plugged(&self, index: usize) -> Result<bool, Error> {
        self.whole.plugged(&self.platform, index)
    }

    fn pipe(&mut self) -> Result<Pipe, Error> {
        (self.display().pipe).ok_or(ErrorKind::Unsupported.at("a lit pipe", 0u8, 0u8))
    }

    pub(crate) fn link_holds(&self, index: usize, link: Link) -> Result<bool, Error> {
        if !self.phy_stands(index)? {
            return Ok(false);
        }
        block(&self.platform, async {
            let mut aux = self.whole.aux(&self.platform, index).await?;
            train::holds(&mut aux, link).await
        })
    }

    pub(crate) fn create_address_space(&mut self) -> Result<AddressSpace, Error> {
        self.run(async |p, whole, _, free| whole.create_address_space(p, free))
    }

    pub(crate) fn destroy_address_space(&mut self, space: &mut AddressSpace) -> Result<(), Error> {
        self.run(async |p, whole, _, free| whole.destroy_address_space_in_place(p, free, space))
    }

    pub(crate) fn create_queue(
        &mut self,
        space: &mut AddressSpace,
        kind: QueueKind,
        slot: u32,
    ) -> Result<GfxQueue, Error> {
        self.on_page(|dev, fence| {
            let spec = QueueSpec { kind, slot, fence };
            dev.run(async |p, whole, _, free| whole.create_user_queue(p, free, space, spec).await)
        })
    }

    pub(crate) fn create_gfx_queue(
        &mut self,
        space: &mut AddressSpace,
        slot: u32,
    ) -> Result<GfxQueue, Error> {
        self.create_queue(space, QueueKind::Graphics, slot)
    }

    pub(crate) fn destroy_gfx_queue(
        &mut self,
        queue: GfxQueue,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        let fence = queue.fence;
        let ended = self
            .run(async |p, whole, v, free| whole.destroy_gfx_queue(p, free, v, queue, space).await);
        self.let_go(fence, ended.is_ok());
        ended
    }

    pub(crate) fn destroy_video_queue(
        &mut self,
        queue: VideoQueue,
        space: &mut AddressSpace,
    ) -> Result<(), Error> {
        let fence = queue.fence;
        let ended = self.run(async |p, whole, v, free| {
            whole.destroy_video_queue(p, free, v, queue, space).await
        });
        self.let_go(fence, ended.is_ok());
        ended
    }

    pub(crate) fn halt(&mut self) -> Result<(), Error> {
        block(&self.platform, self.whole.halt(&self.platform))
    }

    pub(crate) fn shutdown(self) -> Result<P, Error> {
        self.end(async |whole, p, v, free| whole.teardown(p, free, v).await)
    }

    pub(crate) fn handoff(self) -> Result<P, Error> {
        self.end(async |whole, p, v, free| whole.handoff_or_teardown(p, free, v).await)
    }

    fn end(
        self,
        end: impl AsyncFnOnce(&mut Whole, &P, &Video, &mut Token<Free>) -> Result<(), Error>,
    ) -> Result<P, Error> {
        let Self {
            mut platform,
            mut whole,
            video,
            stuck,
        } = self;
        let ended = enter(&mut platform, |p, free| {
            block(p, end(&mut whole, p, &video, free))
        });
        stuck.into_iter().for_each(|page| platform.dma_free(page));
        ended.map(|()| platform)
    }
}

impl<R: RawLock> Whole<R> {
    pub(crate) async fn ensure_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl Before<level::Video>>,
        v: &impl VideoDoor,
    ) -> Result<(), Error> {
        let mut video = self.video.take(p, held).await;
        let (video, held) = video.parts();
        self.wake_video(p, held, video, v).await
    }

    pub(crate) async fn pump_video<P: Platform>(
        &self,
        p: &P,
        held: &mut Token<impl level::Outside>,
        v: &impl VideoDoor,
    ) -> Result<bool, Error> {
        self.live()?;
        match vcn5::pump(p, held, v).await {
            Ok(runs) => Ok(runs),
            Err(hung) => self.video_hung(p, held, v, hung).await,
        }
    }
}
