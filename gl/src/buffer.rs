use core::ops::Range;
use std::sync::Arc;

use stel_core::pm4::DmaCopy;

use crate::gl_defs::{
    GL_DYNAMIC_STORAGE_BIT_EXT, GL_MAP_INVALIDATE_BUFFER_BIT, GL_MAP_READ_BIT,
    GL_MAP_UNSYNCHRONIZED_BIT, GL_MAP_WRITE_BIT, GL_STATIC_DRAW,
};
use crate::gpu::{Gpu, Mem, Recorder, Run};

#[derive(Clone, Copy)]
pub(crate) struct Map {
    pub at: usize,
    pub len: usize,
    pub access: u32,
}

pub(crate) struct Buffer {
    pub name: u32,
    pub size: usize,
    pub usage: u32,
    pub mem: Option<Arc<Mem>>,
    pub map: Option<Map>,
    pub immutable: bool,
    pub storage_flags: u32,
    last_used: Option<Arc<Run>>,
    written_by_card: bool,
}

const ALL: u32 = GL_MAP_READ_BIT | GL_MAP_WRITE_BIT | GL_DYNAMIC_STORAGE_BIT_EXT;

impl Buffer {
    pub(crate) fn new(name: u32) -> Self {
        Self {
            name,
            size: 0,
            usage: GL_STATIC_DRAW,
            mem: None,
            map: None,
            immutable: false,
            storage_flags: ALL,
            last_used: None,
            written_by_card: false,
        }
    }

    pub(crate) fn range(&self, at: isize, len: isize) -> Option<Range<usize>> {
        let [at, len] = [usize::try_from(at).ok()?, usize::try_from(len).ok()?];
        let end = at.checked_add(len)?;
        (end <= self.size).then_some(at..end)
    }

    pub(crate) fn used_by(&mut self, rec: &mut Recorder) -> Option<&Arc<Mem>> {
        let mem = self.mem.as_ref()?;
        rec.hold(mem);
        self.last_used = Some(rec.run());
        Some(mem)
    }

    /// Waits for every context's work on it, but not for what another has yet
    /// to submit.
    fn settle(&mut self, rec: &mut Recorder) {
        rec.flush();
        rec.finish();
        let end = self.last_used.as_ref().map(|run| run.get());
        if let Some(Some(end)) = end {
            end.wait(u64::MAX).ok();
        }
        self.written_by_card &= matches!(end, Some(None));
    }

    /// A recording holds what it uses until it has run.
    fn idle(&self) -> bool {
        self.mem.as_ref().is_none_or(|m| Arc::strong_count(m) == 1)
    }

    pub(crate) fn orphan(&mut self, gpu: &Arc<Gpu>, size: usize) -> bool {
        self.map = None;
        if self.size != size || self.mem.is_none() || !self.idle() {
            self.mem = Mem::new(gpu, size as u64, 4096);
            (self.last_used, self.written_by_card) = (None, false);
        }
        self.size = if self.mem.is_some() { size } else { 0 };
        self.mem.is_some()
    }

    pub(crate) fn write(&mut self, rec: &mut Recorder, at: usize, bytes: &[u8]) {
        let Some(mem) = self.mem.as_ref().filter(|_| !bytes.is_empty()) else {
            return;
        };
        if self.idle() {
            return mem.chunk.put(at as u64, bytes);
        }
        match rec.cb.upload_bytes(bytes, 16) {
            Ok(va) => self.fill(rec, at, va, bytes.len()),
            Err(_) => crate::report("no memory to upload a buffer's bytes through"),
        }
    }

    pub(crate) fn fill(&mut self, rec: &mut Recorder, at: usize, src: u64, len: usize) {
        rec.end_rendering();
        let Some(mem) = self.used_by(rec) else { return };
        let dst = mem.chunk.va + at as u64;
        self.written_by_card = true;
        rec.cb.emit_full_barrier();
        rec.cb.emit_cp_dma([DmaCopy {
            dst,
            src,
            bytes: len as u64,
            fill: false,
        }]);
        rec.cb.emit_full_barrier();
    }

    pub(crate) fn read(&mut self, rec: &mut Recorder, at: usize, len: usize) -> Option<Vec<u8>> {
        if self.written_by_card {
            self.settle(rec);
        }
        let has = self.size.saturating_sub(at).min(len);
        match &self.mem {
            Some(mem) if has > 0 => mem.chunk.get(at as u64, has),
            _ => Some(Vec::new()),
        }
    }

    pub(crate) fn map(&mut self, gpu: &Arc<Gpu>, rec: &mut Recorder, map: Map) -> Option<*mut u8> {
        let wants = |bit| map.access & bit != 0;
        if wants(GL_MAP_INVALIDATE_BUFFER_BIT) && !self.immutable {
            self.orphan(gpu, self.size);
        }
        let used = self.written_by_card || wants(GL_MAP_WRITE_BIT) && !self.idle();
        if used && !wants(GL_MAP_UNSYNCHRONIZED_BIT) {
            self.settle(rec);
        }
        let at = self.mem.as_ref()?.chunk.place(map.at as u64).1;
        self.map = Some(map);
        Some(at)
    }
}
