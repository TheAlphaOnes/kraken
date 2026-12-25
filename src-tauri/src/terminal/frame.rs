//! Turns the engine's render state into compact binary frames.
//! `src/features/terminal/frame.ts` reads the same layout.
//!
//! All numbers are little endian. Rows that did not change are left out.

use std::collections::{HashMap, HashSet};

use libghostty_vt::{
    RenderState, Terminal,
    error::Result,
    kitty::graphics::{ImageFormat, PlacementIterator},
    render::{CellIterator, Colors, CursorVisualStyle, Dirty, RowIterator, Snapshot},
    screen::{CellWide, Screen},
    style::{RgbColor, StyleColor},
    terminal::Mode,
};

use super::logo;

const CELL_WORDS: usize = 4;
/// Glyph ids use 20 bits. The table starts over long before that.
const MAX_GLYPHS: u32 = 60_000;

mod flag {
    pub const WIDE: u32 = 1 << 20;
    pub const SELECTED: u32 = 1 << 21;
    pub const BLINK: u32 = 1 << 22;
    pub const STRIKETHROUGH: u32 = 1 << 23;
    pub const OVERLINE: u32 = 1 << 24;
    pub const UNDERLINE_SHIFT: u32 = 25;
}

const STYLE_BOLD: u8 = 1;
const STYLE_ITALIC: u8 = 2;
const STYLE_WIDE: u8 = 4;

#[derive(PartialEq, Eq, Hash)]
enum GlyphKey {
    Single(char, u8),
    Cluster(String, u8),
}

#[derive(Default)]
struct Glyphs {
    ids: HashMap<GlyphKey, u32>,
    /// Encoded entries that the webview does not have yet.
    fresh: Vec<u8>,
    fresh_count: u32,
}

impl Glyphs {
    fn id(&mut self, chars: &[char], style: u8) -> u32 {
        let key = match chars {
            [single] => GlyphKey::Single(*single, style),
            _ => GlyphKey::Cluster(chars.iter().collect(), style),
        };
        let next = u32::try_from(self.ids.len()).unwrap_or(0) + 1;
        *self.ids.entry(key).or_insert_with(|| {
            let text: String = chars.iter().collect();
            put_u32(&mut self.fresh, next);
            put_u32(&mut self.fresh, u32::from(style));
            put_u32(&mut self.fresh, text.len() as u32);
            self.fresh.extend_from_slice(text.as_bytes());
            pad(&mut self.fresh);
            self.fresh_count += 1;
            next
        })
    }
}

/// Everything in a frame besides rows and images. Compared to skip idle frames.
#[derive(Clone, PartialEq)]
struct Header([u32; 13]);

pub struct Encoder {
    state: RenderState<'static>,
    rows: RowIterator<'static>,
    cells: CellIterator<'static>,
    placements: PlacementIterator<'static>,
    glyphs: Glyphs,
    /// The cells the webview holds.
    shown: Vec<u32>,
    grid: (u16, u16),
    header: Option<Header>,
    shown_placements: Vec<u8>,
    /// Images the webview holds, by id and generation.
    shown_images: HashSet<(u32, u64)>,
    restart: bool,
    graphemes: Vec<char>,
    row: Vec<u32>,
}

impl Encoder {
    pub fn new() -> Result<Self> {
        Ok(Self {
            state: RenderState::new()?,
            rows: RowIterator::new()?,
            cells: CellIterator::new()?,
            placements: PlacementIterator::new()?,
            glyphs: Glyphs::default(),
            shown: Vec::new(),
            grid: (0, 0),
            header: None,
            shown_placements: Vec::new(),
            shown_images: HashSet::new(),
            restart: true,
            graphemes: Vec::new(),
            row: Vec::new(),
        })
    }

    /// Makes the next frame complete, for a webview that holds nothing yet.
    pub fn restart(&mut self) {
        self.restart = true;
    }

    /// Encodes what changed since the last frame, or `None` if nothing did.
    pub fn encode(&mut self, terminal: &Terminal<'static, '_>, cell: (u16, u16)) -> Result<Option<Vec<u8>>> {
        let snapshot = self.state.update(terminal)?;
        let grid = (snapshot.cols()?, snapshot.rows()?);
        let restart = self.restart || self.glyphs.ids.len() as u32 > MAX_GLYPHS;
        if restart {
            self.glyphs = Glyphs::default();
            self.shown_images.clear();
            self.shown_placements.clear();
        }
        let full = restart || grid != self.grid || snapshot.dirty()? == Dirty::Full;
        if restart || grid != self.grid {
            self.shown = vec![u32::MAX; usize::from(grid.0) * usize::from(grid.1) * CELL_WORDS];
            self.grid = grid;
        }

        let colors = snapshot.colors()?;
        let header = header(terminal, &snapshot, &colors, grid)?;

        let mut body = Vec::new();
        let mut row_count = 0_u32;
        let stride = usize::from(grid.0) * CELL_WORDS;
        let mut rows = self.rows.update(&snapshot)?;
        let mut y = 0_usize;
        while let Some(row) = rows.next() {
            if y >= usize::from(grid.1) {
                break;
            }
            if full || row.dirty()? {
                row.set_dirty(false)?;
                let selection = row.selection()?.map(|range| range.start_x..=range.end_x);
                self.row.clear();
                let mut cells = self.cells.update(row)?;
                let mut x = 0_u16;
                while let Some(cell) = cells.next() {
                    if x >= grid.0 {
                        break;
                    }
                    let selected = selection.as_ref().is_some_and(|range| range.contains(&x));
                    let words =
                        encode_cell(cell, &colors, selected, &mut self.glyphs, &mut self.graphemes)?;
                    self.row.extend_from_slice(&words);
                    x += 1;
                }
                self.row.resize(stride, 0);

                let shown = &mut self.shown[y * stride..(y + 1) * stride];
                if *shown != self.row[..] {
                    shown.copy_from_slice(&self.row);
                    put_u32(&mut body, y as u32);
                    self.row.iter().for_each(|word| put_u32(&mut body, *word));
                    row_count += 1;
                }
            }
            y += 1;
        }
        snapshot.set_dirty(Dirty::Clean)?;

        let images = self.encode_images(terminal, cell, colors.cursor)?;
        let unchanged = !restart
            && row_count == 0
            && images.is_none()
            && self.header.as_ref() == Some(&header);
        if unchanged {
            return Ok(None);
        }

        let mut frame = Vec::with_capacity(96 + self.glyphs.fresh.len() + body.len());
        put_u32(&mut frame, u32::from(restart));
        header.0.iter().for_each(|word| put_u32(&mut frame, *word));
        put_u32(&mut frame, self.glyphs.fresh_count);
        put_u32(&mut frame, row_count);
        put_u32(&mut frame, u32::from(images.is_some()));
        frame.append(&mut self.glyphs.fresh);
        self.glyphs.fresh_count = 0;
        frame.append(&mut body);
        if let Some(mut images) = images {
            frame.append(&mut images);
        }
        self.header = Some(header);
        self.restart = false;
        Ok(Some(frame))
    }

    /// Placements, then the pixels of images that the webview does not hold.
    fn encode_images(
        &mut self,
        terminal: &Terminal<'static, '_>,
        cell: (u16, u16),
        cursor: Option<RgbColor>,
    ) -> Result<Option<Vec<u8>>> {
        let graphics = terminal.kitty_graphics()?;
        let mut placements = Vec::new();
        let mut count = 0_u32;
        let mut uploads = Vec::new();
        let mut upload_count = 0_u32;
        let mut visible = HashSet::new();

        let mut iteration = self.placements.update(&graphics)?;
        while let Some(placement) = iteration.next() {
            let id = placement.image_id()?;
            let Some(image) = graphics.image(id) else {
                continue;
            };
            let info = placement.placement_render_info(&image, terminal)?;
            if !info.viewport_visible {
                continue;
            }
            let key = (id, image.generation()?);
            if !self.shown_images.contains(&key) && !visible.contains(&key) {
                let (width, height) = (image.width()?, image.height()?);
                let Some(mut pixels) = to_rgba(image.data()?, image.format()?, width, height) else {
                    continue;
                };
                if let (logo::ID, Some(color)) = (id, cursor) {
                    pixels.chunks_exact_mut(4).for_each(|pixel| pixel[..3].copy_from_slice(&[color.r, color.g, color.b]));
                }
                for word in [id, key.1 as u32, width, height] {
                    put_u32(&mut uploads, word);
                }
                uploads.extend_from_slice(&pixels);
                upload_count += 1;
            }
            visible.insert(key);

            let x = info.viewport_col * i32::from(cell.0) + placement.x_offset()? as i32;
            let y = info.viewport_row * i32::from(cell.1) + placement.y_offset()? as i32;
            for word in [
                id,
                key.1 as u32,
                x as u32,
                y as u32,
                info.pixel_width,
                info.pixel_height,
                info.source_x,
                info.source_y,
                info.source_width,
                info.source_height,
                placement.z()? as u32,
            ] {
                put_u32(&mut placements, word);
            }
            count += 1;
        }

        if placements == self.shown_placements && upload_count == 0 {
            return Ok(None);
        }
        // The webview drops images that are out of view, so they are sent again.
        self.shown_images = visible;
        let mut encoded = Vec::with_capacity(8 + placements.len() + uploads.len());
        put_u32(&mut encoded, count);
        encoded.extend_from_slice(&placements);
        put_u32(&mut encoded, upload_count);
        encoded.append(&mut uploads);
        self.shown_placements = placements;
        Ok(Some(encoded))
    }
}

fn header(
    terminal: &Terminal<'static, '_>,
    snapshot: &Snapshot<'_, '_>,
    colors: &Colors,
    grid: (u16, u16),
) -> Result<Header> {
    const HIDDEN: u32 = 255;
    let position = snapshot.cursor_viewport()?;
    let shape = match (snapshot.cursor_visible()?, position) {
        (true, Some(_)) => match snapshot.cursor_visual_style()? {
            CursorVisualStyle::Bar => 0,
            CursorVisualStyle::Underline => 2,
            CursorVisualStyle::BlockHollow => 3,
            _ => 1,
        },
        _ => HIDDEN,
    };
    let (x, y) = position.map_or((0, 0), |cursor| {
        (u32::from(cursor.x) - u32::from(cursor.at_wide_tail), u32::from(cursor.y))
    });
    let bar = terminal.scrollbar()?;
    let modes = u32::from(terminal.is_mouse_tracking()?)
        | u32::from(terminal.mode(Mode::ANY_MOUSE)?) << 1
        | u32::from(terminal.active_screen()? == Screen::Alternate) << 2
        | u32::from(!terminal.kitty_keyboard_flags()?.is_empty()) << 3;
    Ok(Header([
        u32::from(grid.0),
        u32::from(grid.1),
        x,
        y,
        shape,
        u32::from(snapshot.cursor_blinking()?),
        modes,
        rgba(colors.foreground, 255),
        rgba(colors.background, 255),
        colors.cursor.map_or(0, |color| rgba(color, 255)),
        u32::try_from(bar.total).unwrap_or(u32::MAX),
        u32::try_from(bar.offset).unwrap_or(u32::MAX),
        u32::try_from(bar.len).unwrap_or(u32::MAX),
    ]))
}

fn encode_cell(
    cell: &libghostty_vt::render::CellIteration<'_, '_>,
    colors: &Colors,
    selected: bool,
    glyphs: &mut Glyphs,
    graphemes: &mut Vec<char>,
) -> Result<[u32; CELL_WORDS]> {
    /// Marks where a Kitty image goes. It is not text.
    const IMAGE_PLACEHOLDER: char = '\u{10EEEE}';

    let raw = cell.raw_cell()?;
    let mut flags = if selected { flag::SELECTED } else { 0 };
    let mut foreground = colors.foreground;
    let mut background = cell.bg_color()?;
    let mut alpha = 255;
    let mut underline = 0;
    let mut glyph_style = 0;
    let mut visible = true;

    if cell.has_styling()? {
        let style = cell.style()?;
        foreground = cell.fg_color()?.unwrap_or(foreground);
        if style.inverse {
            let previous = background.unwrap_or(colors.background);
            background = Some(foreground);
            foreground = previous;
        }
        if style.faint {
            alpha = 128;
        }
        visible = !style.invisible;
        glyph_style |= if style.bold { STYLE_BOLD } else { 0 };
        glyph_style |= if style.italic { STYLE_ITALIC } else { 0 };
        flags |= if style.blink { flag::BLINK } else { 0 };
        flags |= if style.strikethrough { flag::STRIKETHROUGH } else { 0 };
        flags |= if style.overline { flag::OVERLINE } else { 0 };
        flags |= (style.underline as u32) << flag::UNDERLINE_SHIFT;
        underline = match style.underline_color {
            StyleColor::None => rgba(foreground, alpha),
            StyleColor::Palette(index) => rgba(colors.palette[usize::from(index.0)], 255),
            StyleColor::Rgb(color) => rgba(color, 255),
        };
    }

    let mut glyph = 0;
    if visible && raw.has_text()? {
        if raw.wide()? == CellWide::Wide {
            flags |= flag::WIDE;
            glyph_style |= STYLE_WIDE;
        }
        let length = cell.graphemes_len()?;
        graphemes.clear();
        graphemes.resize(length, '\0');
        cell.graphemes_buf(graphemes)?;
        if !matches!(graphemes[..], [] | [' '] | [IMAGE_PLACEHOLDER, ..]) {
            glyph = glyphs.id(graphemes, glyph_style);
        }
    }

    Ok([
        glyph | flags,
        rgba(foreground, alpha),
        // No color, so the panel and images below the text show through.
        background.map_or(0, |color| rgba(color, 255)),
        underline,
    ])
}

/// `None` when the data does not fit the size it claims.
fn to_rgba(data: &[u8], format: ImageFormat, width: u32, height: u32) -> Option<Vec<u8>> {
    let pixels = (width as usize).checked_mul(height as usize)?;
    let channels = match format {
        ImageFormat::Gray => 1,
        ImageFormat::GrayAlpha => 2,
        ImageFormat::Rgb => 3,
        ImageFormat::Rgba => 4,
        // The engine stores a PNG in decoded form.
        _ => return None,
    };
    let data = data.get(..pixels.checked_mul(channels)?)?;
    if channels == 4 {
        return Some(data.to_vec());
    }
    let mut out = Vec::with_capacity(pixels * 4);
    for pixel in data.chunks_exact(channels) {
        out.extend_from_slice(&match *pixel {
            [gray] => [gray, gray, gray, 255],
            [gray, alpha] => [gray, gray, gray, alpha],
            [red, green, blue] => [red, green, blue, 255],
            _ => return None,
        });
    }
    Some(out)
}

/// Red in the lowest byte, which is the order the GPU reads.
fn rgba(color: RgbColor, alpha: u32) -> u32 {
    u32::from(color.r) | u32::from(color.g) << 8 | u32::from(color.b) << 16 | alpha << 24
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn pad(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}
