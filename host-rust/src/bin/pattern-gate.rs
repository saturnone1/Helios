// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Forward only complete frames matching the owned two-color full-display fixture.
use std::io::{self, Read, Write};

/// Verify every row and pixel before allowing the frame into the encoder.
fn pattern(bytes: &[u8], width: usize) -> bool {
    let stride = width * 4;
    let row = &bytes[..stride];
    let left = [120, 80, 40];
    let right = [40, 80, 120];
    let mut switched = false;
    for pixel in row.as_chunks::<4>().0 {
        if pixel[..3] == right {
            switched = true;
        } else if switched || pixel[..3] != left {
            return false;
        }
    }
    row[..3] == left && switched && bytes.chunks_exact(stride).all(|r| r == row)
}

fn main() -> io::Result<()> {
    let size = std::env::args()
        .skip(1)
        .map(|s| s.parse::<usize>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(io::Error::other)?;
    if size.len() != 2 || !(160..=1920).contains(&size[0]) || !(90..=1080).contains(&size[1]) {
        return Err(io::Error::other("invalid dimensions"));
    }
    let mut data = vec![0; size[0] * size[1] * 4];
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    while input.read_exact(&mut data).is_ok() {
        if pattern(&data, size[0]) {
            output.write_all(&data)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_overlay_even_on_last_row() {
        let row = [120, 80, 40, 255, 40, 80, 120, 255];
        let mut frame = row.repeat(3);
        assert!(pattern(&frame, 2));
        frame[19] = 0;
        assert!(!pattern(&frame, 2));
    }
}
