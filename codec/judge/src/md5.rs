//! MD5, by RFC 1321: what the suites sign their pictures with.

const S: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9,
    14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15,
    21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];

pub(crate) struct Md5 {
    state: [u32; 4],
    /// The bytes after the last whole block.
    tail: Vec<u8>,
    length: u64,
}

impl Md5 {
    pub(crate) fn new() -> Self {
        Self {
            state: [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476],
            tail: Vec::new(),
            length: 0,
        }
    }

    pub(crate) fn update(&mut self, bytes: &[u8]) {
        self.length = self.length.wrapping_add(bytes.len() as u64);
        let missing = (64 - self.tail.len()).min(bytes.len());
        let (begins, bytes) = bytes.split_at(missing);
        self.tail.extend_from_slice(begins);
        if let Ok(block) = self.tail.as_slice().try_into() {
            self.state = block_step(self.state, block);
            self.tail.clear();
        }
        let (blocks, rest) = bytes.as_chunks::<64>();
        for block in blocks {
            self.state = block_step(self.state, block);
        }
        self.tail.extend_from_slice(rest);
    }

    pub(crate) fn finish(mut self) -> String {
        let bits = self.length.wrapping_mul(8);
        let mut padding = vec![0x80];
        padding.resize(
            (self.tail.len() + 9).next_multiple_of(64) - self.tail.len() - 8,
            0,
        );
        padding.extend(bits.to_le_bytes());
        self.update(&padding);
        self.state
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}

fn block_step(state: [u32; 4], block: &[u8; 64]) -> [u32; 4] {
    let mut x = [0u32; 16];
    for (word, bytes) in x.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*bytes);
    }
    let [mut a, mut b, mut c, mut d] = state;
    for (i, shift) in S.into_iter().enumerate() {
        let (f, g) = match i / 16 {
            0 => (b & c | !b & d, i),
            1 => (d & b | !d & c, (5 * i + 1) % 16),
            2 => (b ^ c ^ d, (3 * i + 5) % 16),
            _ => (c ^ (b | !d), 7 * i % 16),
        };
        // RFC 1321, 3.4: T[i] is the integer part of 4294967296 * abs(sin(i)).
        let t = (f64::from(i as u32 + 1).sin().abs() * 4_294_967_296.0) as u32;
        let sum = a.wrapping_add(f).wrapping_add(t).wrapping_add(x[g]);
        let next_a = d;
        d = c;
        c = b;
        b = b.wrapping_add(sum.rotate_left(shift));
        a = next_a;
    }
    [
        state[0].wrapping_add(a),
        state[1].wrapping_add(b),
        state[2].wrapping_add(c),
        state[3].wrapping_add(d),
    ]
}

#[cfg(test)]
mod tests {
    use super::Md5;

    fn md5(parts: &[&[u8]]) -> String {
        let mut sum = Md5::new();
        for part in parts {
            sum.update(part);
        }
        sum.finish()
    }

    #[test]
    fn the_rfc_test_suite() {
        assert_eq!(md5(&[]), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5(&[b"a", b"bc"]), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5(&[b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789"]),
            "d174ab98d277d9f5a5611c2c9f419d9f"
        );
        let digits = b"1234567890".repeat(8);
        assert_eq!(md5(&[&digits]), "57edf4a22be3c955ac49da2e2107b67a");
        assert_eq!(
            md5(&[&digits[..63], &digits[63..65], &digits[65..]]),
            md5(&[&digits])
        );
    }
}
