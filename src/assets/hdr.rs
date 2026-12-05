//! Radiance .hdr images, used for image based lighting.

/// Reads a Radiance .hdr (RGBE) image. Returns width, height and RGB floats, bottom row first
/// (the way OpenGL wants them).
pub fn decode_hdr(bytes: &[u8]) -> Result<(u32, u32, Vec<f32>), String> {
    let mut pos = 0;
    let mut next_line = || -> Option<&[u8]> {
        if pos >= bytes.len() {
            return None;
        }
        let start = pos;
        while pos < bytes.len() && bytes[pos] != b'\n' {
            pos += 1;
        }
        let line = &bytes[start..pos];
        pos += 1;
        Some(line)
    };

    let first = next_line().ok_or("empty file")?;
    if !first.starts_with(b"#?") {
        return Err("not a Radiance .hdr file".into());
    }
    loop {
        let line = next_line().ok_or("header never ends")?;
        if line.is_empty() {
            break;
        }
        if line.starts_with(b"FORMAT=") && line != b"FORMAT=32-bit_rle_rgbe" {
            return Err(format!("unsupported format {}", String::from_utf8_lossy(line)));
        }
    }
    let size_line = String::from_utf8_lossy(next_line().ok_or("missing size")?).into_owned();
    let parts: Vec<&str> = size_line.split_whitespace().collect();
    let (height, width) = match parts.as_slice() {
        ["-Y", h, "+X", w] => (h.parse::<usize>().map_err(|e| e.to_string())?, w.parse::<usize>().map_err(|e| e.to_string())?),
        _ => return Err(format!("unsupported orientation '{size_line}'")),
    };

    let data = &bytes[pos.min(bytes.len())..];
    let mut cursor = 0;
    let mut take = |count: usize| -> Result<&[u8], String> {
        let slice = data.get(cursor..cursor + count).ok_or("file ends early")?;
        cursor += count;
        Ok(slice)
    };

    let mut rgbe = vec![0u8; width * height * 4];
    let mut scanline = vec![0u8; width * 4];
    for y in 0..height {
        let head = take(4)?.to_vec();
        let rle = (8..=0x7fff).contains(&width) && head[0] == 2 && head[1] == 2 && head[2] & 0x80 == 0;
        if rle {
            if ((head[2] as usize) << 8 | head[3] as usize) != width {
                return Err("bad scanline width".into());
            }
            //each channel is stored separately, run-length encoded
            for channel in 0..4 {
                let mut x = 0;
                while x < width {
                    let count = take(1)?[0] as usize;
                    if count > 128 {
                        let run = count - 128;
                        let value = take(1)?[0];
                        if x + run > width {
                            return Err("run too long".into());
                        }
                        for i in 0..run {
                            scanline[(x + i) * 4 + channel] = value;
                        }
                        x += run;
                    } else {
                        if count == 0 || x + count > width {
                            return Err("bad literal run".into());
                        }
                        for (i, &value) in take(count)?.iter().enumerate() {
                            scanline[(x + i) * 4 + channel] = value;
                        }
                        x += count;
                    }
                }
            }
        } else {
            //flat pixels
            scanline[..4].copy_from_slice(&head);
            scanline[4..].copy_from_slice(take(width * 4 - 4)?);
        }
        let row = height - 1 - y; //flip: file is top row first
        rgbe[row * width * 4..(row + 1) * width * 4].copy_from_slice(&scanline);
    }

    let rgb = rgbe
        .chunks_exact(4)
        .flat_map(|p| {
            if p[3] == 0 {
                [0.0; 3]
            } else {
                let scale = 2f32.powi(p[3] as i32 - 136);
                [p[0] as f32 * scale, p[1] as f32 * scale, p[2] as f32 * scale]
            }
        })
        .collect();
    Ok((width as u32, height as u32, rgb))
}

#[cfg(test)]
mod tests {
    use super::decode_hdr;

    fn header(width: usize, height: usize) -> Vec<u8> {
        format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {height} +X {width}\n").into_bytes()
    }

    #[test]
    fn flat_pixels() {
        let mut file = header(2, 2);
        //top row: red 1.0, green 1.0 ; bottom row: blue 0.5, black
        file.extend([128, 0, 0, 129, 0, 128, 0, 129, 0, 0, 128, 128, 0, 0, 0, 0]);
        let (w, h, rgb) = decode_hdr(&file).unwrap();
        assert_eq!((w, h), (2, 2));
        //bottom row first after flipping
        assert_eq!(&rgb[0..3], &[0.0, 0.0, 0.5]);
        assert_eq!(&rgb[3..6], &[0.0, 0.0, 0.0]);
        assert_eq!(&rgb[6..9], &[1.0, 0.0, 0.0]);
        assert_eq!(&rgb[9..12], &[0.0, 1.0, 0.0]);
    }

    #[test]
    fn run_length_encoded() {
        let width = 10;
        let mut file = header(width, 1);
        file.extend([2, 2, 0, width as u8]);
        //r: run of 10 x 128
        file.extend([128 + 10, 128]);
        //g: literal 3 values then run of 7 x 0
        file.extend([3, 64, 64, 64, 128 + 7, 0]);
        //b: run of 10 x 0
        file.extend([128 + 10, 0]);
        //e: run of 10 x 129 (scale 2^-7, so 128 -> 1.0)
        file.extend([128 + 10, 129]);
        let (w, h, rgb) = decode_hdr(&file).unwrap();
        assert_eq!((w, h), (10, 1));
        assert_eq!(&rgb[0..3], &[1.0, 0.5, 0.0]);
        assert_eq!(&rgb[27..30], &[1.0, 0.0, 0.0]);
    }
}
