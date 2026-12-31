use std::sync::Arc;

use stel_vk::File;
use stel_vk::sync::Point;

use crate::gpu::Gpu;

pub(crate) struct Fence {
    pub gpu: Arc<Gpu>,
    pub end: End,
}

pub(crate) enum End {
    Ours(Point),
    Theirs(File),
}

impl Fence {
    pub(crate) fn passed(&self) -> bool {
        match &self.end {
            End::Ours(at) => self.gpu.is_lost() || at.done(),
            End::Theirs(_) => self.wait(0),
        }
    }

    pub(crate) fn wait(&self, ns: u64) -> bool {
        match &self.end {
            End::Ours(at) => at.wait(ns).unwrap_or(true),
            End::Theirs(file) => self.gpu.shared.wait_file(file, ns).unwrap_or(true),
        }
    }

    pub(crate) fn file(&self) -> Option<File> {
        match &self.end {
            End::Ours(at) => at.file().ok(),
            End::Theirs(file) => File::copy_of(file.fd()),
        }
    }
}
