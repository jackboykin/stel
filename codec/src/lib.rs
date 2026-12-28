//! Video codecs written from their specifications alone.
//!
//! A stream that breaks the specification is `Error::Invalid`. What is not
//! implemented is `Error::Refused`; a wrong picture is never returned.

#![no_std]

extern crate alloc;

pub mod av1;
mod bits;
pub mod h264;
pub mod ivf;
mod judge;
mod picture;

pub use judge::{Judged, Nv12};
pub use picture::{Picture, Plane};

/// Why a stream was not decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The stream is not one the specification allows. Names the section and
    /// the rule broken.
    Invalid(&'static str),
    /// The stream needs a part of the specification that is not written yet.
    /// Names the section. A decoder refuses rather than guess: no picture it
    /// hands out is wrong.
    Refused(&'static str),
}
