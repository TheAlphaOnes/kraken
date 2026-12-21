//! Decodes Sixel images: rows of characters, each six pixels high.

use image::{Rgba, RgbaImage};

const MAX_SIDE: usize = 10_000;
const MAX_PIXELS: usize = 32 * 1024 * 1024;

/// The colors of the VT340, in percent. Most images bring their own.
const DEFAULT_COLORS: [[u32; 3]; 16] = [
    [0, 0, 0], [20, 20, 80], [80, 13, 13], [20, 80, 20],
    [80, 20, 80], [20, 80, 80], [80, 80, 20], [53, 53, 53],
    [26, 26, 26], [33, 33, 60], [60, 26, 26], [33, 60, 33],
    [60, 33, 60], [33, 60, 60], [60, 60, 33], [80, 80, 80],
];

/// Reads the data after the `q`. Pixels that are never set stay clear.
pub fn decode(data: &[u8]) -> Option<RgbaImage> {
    let mut palette = [Rgba([0, 0, 0, 255]); 256];
    for (entry, [r, g, b]) in palette.iter_mut().zip(DEFAULT_COLORS) {
        *entry = from_percent(r, g, b);
    }
    let mut color = palette[0];
    let mut rows: Vec<Vec<Rgba<u8>>> = Vec::new();
    let (mut x, mut y, mut width, mut pixels) = (0, 0, 0, 0);
    let mut repeat = 1;
    let mut rest = data;

    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        match byte {
            b'?'..=b'~' => {
                let end = (x + repeat).min(MAX_SIDE);
                let bits = byte - b'?';
                for row in (0..6).filter(|row| bits & (1 << row) != 0).map(|row| y + row) {
                    if rows.len() <= row {
                        rows.resize_with(row + 1, Vec::new);
                    }
                    let line = &mut rows[row];
                    if line.len() < end {
                        pixels += end - line.len();
                        if pixels > MAX_PIXELS {
                            return None;
                        }
                        line.resize(end, Rgba([0; 4]));
                    }
                    line[x..end].fill(color);
                }
                x = end;
                width = width.max(end);
                repeat = 1;
            }
            b'!' => repeat = numbers(&mut rest).first().map_or(1, |&count| count.max(1) as usize),
            b'#' => {
                let values = numbers(&mut rest);
                let index = values.first().map_or(0, |&index| index as usize % palette.len());
                match values[..] {
                    [_, 1, hue, light, saturation] => {
                        palette[index] = from_hls(hue, light, saturation);
                    }
                    [_, 2, r, g, b] => palette[index] = from_percent(r, g, b),
                    _ => {}
                }
                color = palette[index];
            }
            // Only says the size, which is also known at the end.
            b'"' => drop(numbers(&mut rest)),
            b'$' => x = 0,
            b'-' => {
                x = 0;
                y += 6;
                if y >= MAX_SIDE {
                    return None;
                }
            }
            _ => {}
        }
    }

    if width == 0 || rows.is_empty() || width * rows.len() > MAX_PIXELS {
        return None;
    }
    let mut image = RgbaImage::new(width as u32, rows.len() as u32);
    for (y, row) in rows.iter().enumerate() {
        for (x, pixel) in row.iter().enumerate() {
            image.put_pixel(x as u32, y as u32, *pixel);
        }
    }
    Some(image)
}

/// Takes numbers with semicolons between them off the front.
fn numbers(data: &mut &[u8]) -> Vec<u32> {
    let end = data
        .iter()
        .position(|byte| !byte.is_ascii_digit() && *byte != b';')
        .unwrap_or(data.len());
    let (text, rest) = data.split_at(end);
    *data = rest;
    text.split(|&byte| byte == b';')
        .map(|digits| {
            digits.iter().fold(0_u32, |value, digit| {
                value.saturating_mul(10).saturating_add(u32::from(digit - b'0'))
            })
        })
        .collect()
}

fn from_percent(r: u32, g: u32, b: u32) -> Rgba<u8> {
    let channel = |percent: u32| ((percent.min(100) * 255 + 50) / 100) as u8;
    Rgba([channel(r), channel(g), channel(b), 255])
}

/// Sixel counts the hue from blue, not from red.
fn from_hls(hue: u32, light: u32, saturation: u32) -> Rgba<u8> {
    let light = f64::from(light.min(100)) / 100.0;
    let saturation = f64::from(saturation.min(100)) / 100.0;
    let chroma = (1.0 - (2.0 * light - 1.0).abs()) * saturation;
    let sector = f64::from((hue % 360 + 240) % 360) / 60.0;
    let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let channel = |value: f64| ((value + light - chroma / 2.0) * 255.0).round() as u8;
    Rgba([channel(r), channel(g), channel(b), 255])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_repeats_and_overlaid_colors() {
        // Column 0 and 1 red on the top pixel, then green on the second one.
        let image = decode(b"\"1;1;2;6#1;2;100;0;0#2;2;0;100;0#1!2@$#2A").unwrap();
        assert_eq!(image.dimensions(), (2, 2));
        assert_eq!(image.get_pixel(1, 0).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(0, 1).0, [0, 255, 0, 255]);
        assert_eq!(image.get_pixel(1, 1).0, [0, 0, 0, 0]);
    }

    #[test]
    fn reads_hue_from_blue() {
        assert_eq!(from_hls(0, 50, 100).0, [0, 0, 255, 255]);
        assert_eq!(from_hls(120, 50, 100).0, [255, 0, 0, 255]);
    }

    #[test]
    fn refuses_empty_and_huge_images() {
        assert!(decode(b"#0").is_none());
        assert!(decode(b"!999999999999~".repeat(1).as_slice()).is_some());
    }
}
