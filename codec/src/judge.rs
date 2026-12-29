use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use super::{Picture, Plane};

/// A frame of 8-bit 4:2:0 samples with its chroma interleaved. A plane is
/// where it starts in `bytes` and its pitch.
pub struct Nv12 {
    pub bytes: Vec<u8>,
    pub luma: (usize, usize),
    pub chroma: (usize, usize),
}

impl Nv12 {
    pub fn window(
        &self,
        (left, top): (usize, usize),
        (width, height): (usize, usize),
        row: impl Fn(usize) -> bool,
    ) -> Picture {
        let plane = |sub: usize, sample: &dyn Fn(usize, usize) -> u8| {
            let (left, top) = (left / sub, top / sub);
            let (width, height) = (width.div_ceil(sub), height.div_ceil(sub));
            let rows = (top..top + height).filter(|&y| row(y));
            let samples: Vec<u16> = rows
                .flat_map(|y| (left..left + width).map(move |x| (x, y)))
                .map(|(x, y)| sample(x, y).into())
                .collect();
            Arc::new(Plane {
                width,
                height: samples.len() / width.max(1),
                samples,
            })
        };
        let b = &self.bytes;
        let ((luma, luma_pitch), (chroma, chroma_pitch)) = (self.luma, self.chroma);
        Picture {
            depth: 8,
            planes: alloc::vec![
                plane(1, &|x, y| b[luma + y * luma_pitch + x]),
                plane(2, &|x, y| b[chroma + y * chroma_pitch + 2 * x]),
                plane(2, &|x, y| b[chroma + y * chroma_pitch + 2 * x + 1]),
            ],
        }
    }
}

#[derive(Default)]
pub struct Judged {
    pub pictures: usize,
    pub right: usize,
    /// The first picture that differs, and how.
    pub first: Option<String>,
}

impl Judged {
    pub fn judge(&mut self, theirs: &Picture, ours: &Picture) {
        match differs(theirs, ours) {
            None => self.right += 1,
            Some(why) => {
                let first = || format!("picture {}: {why}", self.pictures);
                self.first.get_or_insert_with(first);
            }
        }
        self.pictures += 1;
    }
}

fn differs(theirs: &Picture, ours: &Picture) -> Option<String> {
    for (n, (a, b)) in theirs.planes.iter().zip(&ours.planes).enumerate() {
        if (a.width, a.height) != (b.width, b.height) {
            return Some(format!(
                "plane {n} is {}x{}, not {}x{}",
                a.width, a.height, b.width, b.height
            ));
        }
        if let Some(at) = a.samples.iter().zip(&b.samples).position(|(x, y)| x != y) {
            let wrong = a
                .samples
                .iter()
                .zip(&b.samples)
                .filter(|(x, y)| x != y)
                .count();
            return Some(format!(
                "plane {n} first differs at ({}, {}): {} where the cpu has {}; {wrong} of {} samples differ",
                at % a.width,
                at / a.width,
                a.samples[at],
                b.samples[at],
                a.samples.len()
            ));
        }
    }
    None
}
