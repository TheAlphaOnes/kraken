//! The Kraken above the first prompt of a new shell. It is a picture, because
//! one made of letters depends on the font and on the height of the lines.

use image::{RgbaImage, imageops};

use super::{images, protocol::Size};

/// The banner of the app without its margin. Its dots are joined, because they would fade at this size.
const PICTURE: &[u8] = include_bytes!("kraken.png");
const ROWS: u16 = 7;

/// The picture in one color, at the cursor, which ends below it. Nothing in a
/// terminal that is too small for it.
pub fn draw(size: Size, color: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let Some(kraken) = images::decode(PICTURE) else { return out };
    let height = u32::from(ROWS) * u32::from(size.cell_height);
    let width = (height * kraken.width() / kraken.height()).max(1);
    let cols = width.div_ceil(size.cell_width.into());
    if cols > size.cols.into() || size.rows < ROWS * 2 {
        return out;
    }
    let [_, r, g, b] = color.to_be_bytes();
    let mut kraken = imageops::resize(&kraken, width, height, imageops::FilterType::Triangle);
    kraken.pixels_mut().for_each(|pixel| pixel.0 = [r, g, b, pixel.0[3]]);
    // As wide as its cells, so that it is drawn pixel by pixel.
    let mut picture = RgbaImage::new(cols * u32::from(size.cell_width), height);
    imageops::replace(&mut picture, &kraken, 0, 0);
    images::draw(&picture, (Some(cols), Some(ROWS.into())), &mut out);
    out.extend_from_slice(b"\r\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_the_kraken_where_there_is_room() {
        let size = Size { cols: 80, rows: 24, cell_width: 10, cell_height: 20 };
        let text = String::from_utf8(draw(size, 0xd31f6b)).unwrap();
        assert!(text.starts_with("\x1b_Ga=T,q=2,f=32,") && text.contains(",v=140,") && text.contains(",r=7,"));
        assert!(text.ends_with("\x1b\\\r\n"));
        assert!(draw(Size { cols: 12, ..size }, 0).is_empty());
        assert!(draw(Size { rows: 10, ..size }, 0).is_empty());
    }
}
