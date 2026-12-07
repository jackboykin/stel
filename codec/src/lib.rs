//! `stel-codec`: video codecs as their specifications write them. For each
//! codec, its syntax, parsed from a stream into the specification's own
//! elements, and its decoding process. Nothing here knows a card or an API.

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
