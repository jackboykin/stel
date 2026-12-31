use std::sync::Arc;

use stel_vk::query::stamp;

use crate::context::Context;
use crate::gl_defs::GL_TIMESTAMP_EXT;
use crate::gpu::{Mem, TICK_NS};

#[derive(Default)]
pub(crate) struct Query {
    pub name: u32,
    pub target: u32,
    stamps: Option<Arc<Mem>>,
    serial: u64,
}

impl Query {
    pub(crate) fn new(name: u32) -> Self {
        Self {
            name,
            ..Self::default()
        }
    }
}

impl Context {
    fn stamp(&mut self, stamps: &Arc<Mem>, i: usize) {
        self.rec.hold(stamps);
        stamp(&mut self.rec.cb, [stamps.word_va(i)]);
    }

    pub(crate) fn begin_query(&mut self, q: &mut Query, target: u32) {
        q.target = target;
        q.stamps = Mem::words(&self.gpu, 2);
        if let Some(stamps) = &q.stamps {
            self.stamp(stamps, 0);
        }
    }

    pub(crate) fn end_query(&mut self, q: &mut Query) {
        if let Some(stamps) = &q.stamps {
            self.stamp(stamps, 1);
            q.serial = self.rec.serial;
        }
    }

    pub(crate) fn has_result_within(&mut self, q: &Query, ns: u64) -> bool {
        self.rec.has_run_within(q.serial, ns)
    }

    pub(crate) fn result(&mut self, q: &Query) -> u64 {
        self.has_result_within(q, u64::MAX);
        let word = |i| q.stamps.as_ref()?.word(i);
        let result = match q.target {
            GL_TIMESTAMP_EXT => word(1).and_then(|t| self.rec.cpu_ns(t)),
            _ => word(0)
                .zip(word(1))
                .map(|(a, b)| b.saturating_sub(a) * TICK_NS),
        };
        result.unwrap_or(0)
    }
}
