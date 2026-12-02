//! A decoded picture, as every decoder here hands it out.

use alloc::vec::Vec;

pub struct Picture {
    /// Bits in a sample.
    pub depth: u8,
    /// Luma alone, or luma and the two chroma planes.
    pub planes: Vec<Plane>,
}

#[derive(Clone)]
pub struct Plane {
    pub width: usize,
    pub height: usize,
    /// Row after row with nothing between, `width * height` samples.
    pub samples: Vec<u16>,
}
