use std::sync::{Arc, Mutex};

use stel_core::gc::v12_0_cb::TARGETS;

use crate::context::Ref;
use crate::gl_defs::{
    GL_BACK, GL_COLOR_ATTACHMENT0, GL_FRAMEBUFFER_COMPLETE, GL_FRAMEBUFFER_INCOMPLETE_ATTACHMENT,
    GL_FRAMEBUFFER_INCOMPLETE_MISSING_ATTACHMENT, GL_FRAMEBUFFER_UNDEFINED_OES,
    GL_FRAMEBUFFER_UNSUPPORTED, GL_NONE,
};
use crate::texture::{Renderbuffer, Store, Texture};

#[derive(Clone)]
pub(crate) enum Attached {
    Texture(Ref<Texture>, u32, u32),
    Renderbuffer(Ref<Renderbuffer>),
    Surface(Arc<Store>),
}

pub(crate) struct Subresource {
    pub store: Arc<Store>,
    pub level: u32,
    pub layer: u32,
}

impl Attached {
    pub(crate) fn subresource(&self) -> Option<Subresource> {
        let (store, [level, layer]) = match self {
            Self::Texture(t, level, layer) => (lock(t).store.clone()?, [*level, *layer]),
            Self::Renderbuffer(r) => (lock(r).store.clone()?, [0, 0]),
            Self::Surface(s) => (Arc::clone(s), [0, 0]),
        };
        let there = level < store.levels && layer < store.mip(level)[2];
        there.then_some(Subresource {
            store,
            level,
            layer,
        })
    }

    pub(crate) fn name(&self) -> u32 {
        match self {
            Self::Texture(t, ..) => lock(t).name,
            Self::Renderbuffer(r) => lock(r).name,
            Self::Surface(_) => 0,
        }
    }
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn seen(a: &Option<Attached>) -> Option<Subresource> {
    a.as_ref()?.subresource()
}

pub(crate) struct Framebuffer {
    pub name: u32,
    pub colors: [Option<Attached>; TARGETS],
    pub depth: Option<Attached>,
    pub stencil: Option<Attached>,
    pub draws: [bool; TARGETS],
    pub reads: Option<usize>,
}

impl Framebuffer {
    pub(crate) fn new(name: u32) -> Self {
        Self {
            name,
            colors: Default::default(),
            depth: None,
            stencil: None,
            draws: core::array::from_fn(|i| i == 0),
            reads: Some(0),
        }
    }

    pub(crate) fn attachments(&self) -> impl Iterator<Item = &Attached> {
        let colors = self.colors.iter().flatten();
        colors.chain(&self.depth).chain(&self.stencil)
    }

    pub(crate) fn status(&self) -> u32 {
        let mut any = false;
        for a in self.attachments() {
            any = true;
            if a.subresource().is_none() {
                return GL_FRAMEBUFFER_INCOMPLETE_ATTACHMENT;
            }
        }
        if let (Some(d), Some(s)) = (seen(&self.depth), seen(&self.stencil))
            && (!Arc::ptr_eq(&d.store, &s.store) || (d.level, d.layer) != (s.level, s.layer))
        {
            return GL_FRAMEBUFFER_UNSUPPORTED;
        }
        match (any, self.name) {
            (true, _) => GL_FRAMEBUFFER_COMPLETE,
            (false, 0) => GL_FRAMEBUFFER_UNDEFINED_OES,
            (false, _) => GL_FRAMEBUFFER_INCOMPLETE_MISSING_ATTACHMENT,
        }
    }

    pub(crate) fn size(&self) -> [u32; 2] {
        let sides = self
            .attachments()
            .filter_map(Attached::subresource)
            .map(|a| a.store.mip(a.level));
        sides
            .map(|[w, h, _]| [w, h])
            .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1])])
            .unwrap_or_default()
    }

    pub(crate) fn buffer_name(&self, i: Option<usize>) -> u32 {
        match (i, self.name) {
            (None, _) => GL_NONE,
            (Some(_), 0) => GL_BACK,
            (Some(i), _) => GL_COLOR_ATTACHMENT0 + i as u32,
        }
    }

    pub(crate) fn draw_target(&self, i: usize) -> Option<Subresource> {
        self.draws[i].then(|| seen(&self.colors[i]))?
    }

    pub(crate) fn read_target(&self) -> Option<Subresource> {
        seen(&self.colors[self.reads?])
    }
}
