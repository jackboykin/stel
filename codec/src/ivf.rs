//! The IVF container the AV1 test vectors come in: a 32-byte header, then
//! each frame as its size in 4 bytes, a timestamp in 8, and its data.

use alloc::string::String;
use alloc::vec::Vec;

pub fn frames(file: &[u8]) -> Result<Vec<&[u8]>, String> {
    if file.get(..4) != Some(b"DKIF") {
        return Err("not an IVF file".into());
    }
    let header = usize::from(u16::from_le_bytes([file[6], file[7]]));
    let mut rest = file
        .get(header..)
        .ok_or("the IVF header runs past the file")?;
    let mut frames = Vec::new();
    while !rest.is_empty() {
        let size = rest
            .first_chunk::<4>()
            .ok_or("an IVF frame header is cut short")?;
        let size = u32::from_le_bytes(*size) as usize;
        frames.push(rest.get(12..12 + size).ok_or("an IVF frame is cut short")?);
        rest = &rest[12 + size..];
    }
    Ok(frames)
}
