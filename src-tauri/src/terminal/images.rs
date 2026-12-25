//! Adds the iTerm2 and Sixel image formats. The engine draws only Kitty images,
//! so the other two are rewritten as Kitty images before the engine reads them.

use std::{borrow::Cow, io::Cursor, mem};

use base64::{
    Engine,
    alphabet,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig, general_purpose::STANDARD},
};
use image::{ImageReader, Limits, RgbaImage};

use super::{protocol::Size, sixel};

const ESCAPE: u8 = 0x1b;
const BELL: u8 = 0x07;
/// Encoded bytes of one image. A longer one is dropped.
const LONGEST_IMAGE: usize = 96 * 1024 * 1024;
/// Decoded bytes of one image.
const LARGEST_IMAGE: u64 = 128 * 1024 * 1024;
const KITTY_CHUNK: usize = 4096;

const ITERM_COMMANDS: [&[u8]; 4] =
    [b"1337;File=", b"1337;MultipartFile=", b"1337;FilePart=", b"1337;FileEnd"];

/// Programs often leave the padding out, or wrap the lines.
const LENIENT: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

/// Reads a PNG, JPEG, GIF (first frame), WebP or BMP.
pub fn decode(data: &[u8]) -> Option<RgbaImage> {
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(LARGEST_IMAGE);
    reader.limits(limits);
    Some(reader.decode().ok()?.into_rgba8())
}

#[derive(Default)]
enum State {
    #[default]
    Text,
    /// Might become an image. The bytes wait in `held`.
    Undecided,
    Image(Format),
}

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Iterm,
    Sixel,
}

#[derive(Default)]
pub struct ImageFilter {
    state: State,
    held: Vec<u8>,
    /// The last byte was an escape inside an image, which may end it.
    escaped: bool,
    too_long: bool,
    /// The arguments and data of an iTerm2 image that comes in parts.
    parts: Option<(String, Vec<u8>)>,
}

impl ImageFilter {
    /// Returns the output with every foreign image replaced.
    pub fn translate<'a>(&mut self, data: &'a [u8], size: Size) -> Cow<'a, [u8]> {
        if matches!(self.state, State::Text) && !data.contains(&ESCAPE) {
            return Cow::Borrowed(data);
        }
        let mut out = Vec::with_capacity(data.len());
        for &byte in data {
            self.read(byte, size, &mut out);
        }
        Cow::Owned(out)
    }

    fn read(&mut self, byte: u8, size: Size, out: &mut Vec<u8>) {
        match self.state {
            State::Text if byte == ESCAPE => {
                self.held.push(byte);
                self.state = State::Undecided;
            }
            State::Text => out.push(byte),
            State::Undecided => {
                if byte == ESCAPE {
                    // The sequence before it ended or was cut off.
                    out.append(&mut self.held);
                    self.held.push(byte);
                    return;
                }
                self.held.push(byte);
                match classify(&self.held) {
                    Some(Some(format)) => self.state = State::Image(format),
                    Some(None) => {}
                    None => {
                        out.append(&mut self.held);
                        self.state = State::Text;
                    }
                }
            }
            State::Image(format) => self.read_image(byte, format, size, out),
        }
    }

    fn read_image(&mut self, byte: u8, format: Format, size: Size, out: &mut Vec<u8>) {
        let ends = (byte == BELL && format == Format::Iterm) || (self.escaped && byte == b'\\');
        // Cancel and substitute abort a sequence. So does any other escape.
        let aborts = matches!(byte, 0x18 | 0x1a) || (self.escaped && !ends);
        if ends || aborts {
            let held = mem::take(&mut self.held);
            let complete = ends && !self.too_long;
            let escaped = mem::take(&mut self.escaped);
            self.too_long = false;
            self.state = State::Text;
            if complete {
                match format {
                    Format::Iterm => self.draw_iterm(&held[2..], size, out),
                    Format::Sixel => draw_sixel(&held, size, out),
                }
            } else if escaped && aborts {
                self.read(ESCAPE, size, out);
                self.read(byte, size, out);
            }
            return;
        }
        if byte == ESCAPE {
            self.escaped = true;
        } else if self.held.len() < LONGEST_IMAGE {
            self.held.push(byte);
        } else {
            self.too_long = true;
        }
    }

    fn draw_iterm(&mut self, command: &[u8], size: Size, out: &mut Vec<u8>) {
        let rest = |name: &[u8]| command.strip_prefix(name);
        if let Some(file) = rest(ITERM_COMMANDS[0]) {
            let Some(colon) = file.iter().position(|&byte| byte == b':') else { return };
            let arguments = String::from_utf8_lossy(&file[..colon]);
            draw_file(&arguments, &file[colon + 1..], size, out);
        } else if let Some(arguments) = rest(ITERM_COMMANDS[1]) {
            self.parts = Some((String::from_utf8_lossy(arguments).into_owned(), Vec::new()));
        } else if let Some(part) = rest(ITERM_COMMANDS[2]) {
            if let Some((_, data)) = &mut self.parts
                && data.len() + part.len() <= LONGEST_IMAGE
            {
                data.extend_from_slice(part);
            }
        } else if let Some((arguments, data)) = self.parts.take() {
            draw_file(&arguments, &data, size, out);
        }
    }
}

/// `Some(None)` means that more bytes are needed, `None` that it is no image.
fn classify(held: &[u8]) -> Option<Option<Format>> {
    match held.get(1) {
        None => Some(None),
        Some(b']') => {
            let body = &held[2..];
            if ITERM_COMMANDS.iter().any(|command| body == *command) {
                return Some(Some(Format::Iterm));
            }
            ITERM_COMMANDS.iter().any(|command| command.starts_with(body)).then_some(None)
        }
        Some(b'P') => match held[2..].split_last() {
            Some((b'q', _)) => Some(Some(Format::Sixel)),
            Some((last, _)) if !last.is_ascii_digit() && *last != b';' => None,
            _ => (held.len() < 64).then_some(None),
        },
        Some(_) => None,
    }
}

fn draw_sixel(held: &[u8], size: Size, out: &mut Vec<u8>) {
    let start = held.iter().position(|&byte| byte == b'q').map_or(held.len(), |at| at + 1);
    if let Some(image) = sixel::decode(&held[start..]) {
        let fit = fit(&image, size, Length::Auto, Length::Auto, true);
        draw(&image, None, fit, out);
        // Sixel leaves the cursor below the start of the image.
        out.push(b'\r');
    }
}

fn draw_file(arguments: &str, data: &[u8], size: Size, out: &mut Vec<u8>) {
    let argument = |name: &str| {
        arguments.split(';').find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
    };
    // Without `inline` it is a download. The app saves no files on its own.
    if argument("inline") != Some("1") {
        return;
    }
    let data: Vec<u8> = data.iter().copied().filter(|byte| !byte.is_ascii_whitespace()).collect();
    let Some(image) = LENIENT.decode(data).ok().and_then(|bytes| decode(&bytes)) else { return };
    let width = Length::parse(argument("width"), size.cols, size.cell_width);
    let height = Length::parse(argument("height"), size.rows, size.cell_height);
    let keeps_shape = argument("preserveAspectRatio") != Some("0");
    draw(&image, None, fit(&image, size, width, height, keeps_shape), out);
}

#[derive(Clone, Copy)]
enum Length {
    Auto,
    Cells(u32),
}

impl Length {
    fn parse(value: Option<&str>, cells: u16, cell: u16) -> Self {
        let parse = |text: &str| text.parse::<u32>().ok();
        let length = value.and_then(|value| {
            if let Some(pixels) = value.strip_suffix("px") {
                parse(pixels).map(|pixels| pixels.div_ceil(u32::from(cell)))
            } else if let Some(percent) = value.strip_suffix('%') {
                parse(percent).map(|percent| u32::from(cells) * percent.min(100) / 100)
            } else {
                parse(value)
            }
        });
        length.map_or(Self::Auto, |length| Self::Cells(length.clamp(1, 1000)))
    }
}

/// The columns and rows to scale to. With one missing, the image keeps its
/// shape. With both missing, it keeps its size.
fn fit(
    image: &RgbaImage,
    size: Size,
    width: Length,
    height: Length,
    keeps_shape: bool,
) -> (Option<u32>, Option<u32>) {
    let cell = (f64::from(size.cell_width), f64::from(size.cell_height));
    let natural = (f64::from(image.width()) / cell.0, f64::from(image.height()) / cell.1);
    match (width, height) {
        (Length::Cells(cols), Length::Cells(rows)) if keeps_shape => {
            if f64::from(cols) / natural.0 <= f64::from(rows) / natural.1 {
                (Some(cols), None)
            } else {
                (None, Some(rows))
            }
        }
        (Length::Cells(cols), Length::Cells(rows)) => (Some(cols), Some(rows)),
        (Length::Cells(cols), Length::Auto) => (Some(cols), None),
        (Length::Auto, Length::Cells(rows)) => (None, Some(rows)),
        // Wider than the screen would be cut off.
        (Length::Auto, Length::Auto) => {
            ((natural.0 > f64::from(size.cols)).then_some(size.cols.into()), None)
        }
    }
}

/// Writes the image in Kitty's format, at the cursor. Without an id the engine gives it one.
pub fn draw(image: &RgbaImage, id: Option<u32>, (cols, rows): (Option<u32>, Option<u32>), out: &mut Vec<u8>) {
    let data = STANDARD.encode(image.as_raw());
    let mut chunks = data.as_bytes().chunks(KITTY_CHUNK).peekable();
    let mut control = format!("a=T,q=2,f=32,s={},v={}", image.width(), image.height());
    for (name, value) in [("i", id), ("c", cols), ("r", rows)] {
        if let Some(value) = value {
            control += &format!(",{name}={value}");
        }
    }
    while let Some(chunk) = chunks.next() {
        let more = u8::from(chunks.peek().is_some());
        out.extend_from_slice(format!("\x1b_G{control},m={more};").as_bytes());
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\x1b\\");
        control = "q=2".into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size { cols: 80, rows: 24, cell_width: 10, cell_height: 20 };

    fn translate(pieces: &[&[u8]]) -> String {
        let mut filter = ImageFilter::default();
        let out: Vec<u8> =
            pieces.iter().flat_map(|piece| filter.translate(piece, SIZE).into_owned()).collect();
        String::from_utf8_lossy(&out).into_owned()
    }

    fn png(width: u32, height: u32) -> String {
        let mut bytes = Vec::new();
        RgbaImage::new(width, height)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        STANDARD.encode(bytes)
    }

    #[test]
    fn leaves_other_output_alone() {
        let text = "a\x1b[31mb\x1b]0;title\x07\x1b]1337;CurrentDir=/x\x07\x1bP+q544e\x1b\\\x1b_Gi=1;AA\x1b\\\x1b\x1b[A\x1b7é";
        assert_eq!(translate(&[text.as_bytes()]), text);
        let bytes: Vec<&[u8]> = text.as_bytes().chunks(1).collect();
        assert_eq!(translate(&bytes), text);
    }

    #[test]
    fn rewrites_iterm_images() {
        let image = format!("x\x1b]1337;File=inline=1;width=4:{}\x07y", png(20, 20));
        let out = translate(&[image.as_bytes()]);
        assert!(out.starts_with("x\x1b_Ga=T,q=2,f=32,s=20,v=20,c=4,m=0;"), "{out}");
        assert!(out.ends_with("\x1b\\y"), "{out}");
        let bytes: Vec<&[u8]> = image.as_bytes().chunks(1).collect();
        assert_eq!(translate(&bytes), out);
    }

    #[test]
    fn joins_iterm_images_that_come_in_parts() {
        let data = png(2000, 10);
        let (first, second) = data.split_at(data.len() / 2);
        let out = translate(&[format!(
            "\x1b]1337;MultipartFile=inline=1\x07\x1b]1337;FilePart={first}\x07\
             \x1b]1337;FilePart={second}\x07\x1b]1337;FileEnd\x07"
        )
        .as_bytes()]);
        // Wider than the screen, so it is scaled to the screen.
        assert!(out.starts_with("\x1b_Ga=T,q=2,f=32,s=2000,v=10,c=80,m=1;"), "{out}");
    }

    #[test]
    fn never_saves_or_draws_downloads() {
        let file = format!("\x1b]1337;File=name=YQ==:{}\x07", png(2, 2));
        assert_eq!(translate(&[file.as_bytes()]), "");
    }

    #[test]
    fn rewrites_sixel_images() {
        let out = translate(&[b"\x1bP0;1;0q#1;2;100;0;0#1!4~-!4~\x1b\\z"]);
        assert!(out.starts_with("\x1b_Ga=T,q=2,f=32,s=4,v=12,m=0;/wAA//8AAP"), "{out}");
        assert!(out.ends_with("\x1b\\\rz"), "{out}");
    }

    #[test]
    fn recovers_from_an_image_that_is_cut_off() {
        assert_eq!(translate(&[b"\x1bPq~~~\x1b[31mred"]), "\x1b[31mred");
    }
}
