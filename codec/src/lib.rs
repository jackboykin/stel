//! `stel-codec`: video codecs as their specifications write them. For each
//! codec, its syntax, parsed from a stream into the specification's own
//! elements, and its decoding process. Nothing here knows a card or an API.
//!
//! - The specification is the only source: no other decoder is read, run or
//!   recalled. Each is pinned (`codec/*-spec.toml`), and its tables are
//!   extracted from the pinned text by `tools/extract-*`, never typed.
//! - A function is one syntax structure or process, and its doc is the
//!   section's number. Syntax elements and variables keep the
//!   specification's names.
//! - What a flag says is present is an `Option`, and the flag is not kept.
//! - A requirement of bitstream conformance is checked where its element is
//!   read: `Error::Invalid`, naming the section and the rule.
//! - What is not written yet is `Error::Refused`, naming the section. No
//!   picture handed out is wrong.
//! - Where the printed text is wrong, the code follows what it means and
//!   says so where it does.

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
