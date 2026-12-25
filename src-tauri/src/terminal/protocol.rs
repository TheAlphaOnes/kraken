//! Messages between the webview and the terminal engine.
//! Keep in step with `src/features/terminal/api.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
    /// Cell size in device pixels.
    pub cell_width: u16,
    pub cell_height: u16,
}

impl Size {
    /// The webview measures the size, so it cannot be trusted to be sane.
    pub fn clamped(self) -> Self {
        Self {
            cols: self.cols.clamp(2, 1000),
            rows: self.rows.clamp(1, 500),
            cell_width: self.cell_width.clamp(1, 200),
            cell_height: self.cell_height.clamp(1, 400),
        }
    }
}

/// Colors as `0xRRGGBB`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Theme {
    pub foreground: u32,
    pub background: u32,
    pub cursor: u32,
    pub ansi: [u32; 16],
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    /// The Option or Alt key on the right, which types special characters.
    #[serde(default)]
    pub right_alt: bool,
    pub ctrl: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum KeyAction {
    Press,
    Repeat,
    Release,
}

#[derive(Debug, Deserialize)]
pub struct KeyInput {
    /// The W3C `KeyboardEvent.code`.
    pub code: String,
    pub action: KeyAction,
    /// The text the key types, if any.
    pub text: Option<String>,
    /// What the key types without modifiers.
    pub unshifted: Option<char>,
    pub modifiers: Modifiers,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PointerAction {
    Press,
    Move,
    Release,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PointerButton {
    None,
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct PointerInput {
    pub action: PointerAction,
    pub button: PointerButton,
    /// Position in the grid, in device pixels. Outside the grid while dragging.
    pub x: f64,
    pub y: f64,
    pub modifiers: Modifiers,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Input {
    Key(KeyInput),
    /// Text from an input method, the emoji picker or dictation.
    Text { text: String },
    Pointer(PointerInput),
    /// Lines to scroll, negative for up, with the pointer position.
    Wheel { lines: i32, pointer: PointerInput },
    ScrollTo { row: u32 },
    Focus { focused: bool },
    Resize { size: Size },
    SelectAll,
    Deselect,
    Clear,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PasteResult {
    Pasted,
    /// The text has line breaks that would run as commands.
    NeedsConfirmation,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct FindResult {
    /// Position of the shown match, from 1. Zero when there is none.
    pub current: usize,
    pub total: usize,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FindStep {
    /// Stay on the nearest match, for a changed query.
    Nearest,
    Next,
    Previous,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Link {
    pub url: String,
    pub row: u32,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct SessionInfo {
    pub id: u32,
    pub title: String,
    pub project: Option<String>,
}

/// Sent to the whole window, because a tab in the background has no channel.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    Title { id: u32, title: String },
    Bell { id: u32 },
    /// `failed` when the shell ended with an error right after it started.
    Exit { id: u32, failed: bool },
}
