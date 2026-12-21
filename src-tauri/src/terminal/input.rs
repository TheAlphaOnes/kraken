//! Turns keyboard and pointer input into the bytes programs expect.

use std::{collections::HashMap, sync::LazyLock};

use libghostty_vt::{
    Terminal,
    error::Result,
    key::{self, Key, Mods, OptionAsAlt},
    mouse,
};

use super::protocol::{
    KeyAction, KeyInput, Modifiers, PointerAction, PointerButton, PointerInput, Size,
};

/// W3C key codes. The engine names its keys the same way, except for letters.
static KEYS: LazyLock<HashMap<String, Key>> = LazyLock::new(|| {
    (1..=175)
        .filter_map(|number| Key::try_from(number).ok())
        .map(|key| {
            let name = format!("{key:?}");
            let code = if name.len() == 1 { format!("Key{name}") } else { name };
            (code, key)
        })
        .collect()
});

/// More than any key or pointer report needs. The library asks for too little
/// space when a report does not fit, and then drops it.
const LONGEST_REPORT: usize = 256;

pub struct InputEncoder {
    keys: key::Encoder<'static>,
    key: key::Event<'static>,
    mouse: mouse::Encoder<'static>,
    pointer: mouse::Event<'static>,
    out: Vec<u8>,
}

impl InputEncoder {
    pub fn new() -> Result<Self> {
        Ok(Self {
            keys: key::Encoder::new()?,
            key: key::Event::new()?,
            mouse: mouse::Encoder::new()?,
            pointer: mouse::Event::new()?,
            out: Vec::new(),
        })
    }

    pub fn key(&mut self, terminal: &Terminal<'_, '_>, input: &KeyInput) -> Result<&[u8]> {
        let modifiers = input.modifiers;
        let shifts_text = modifiers.shift
            && input.text.as_deref().is_some_and(|text| {
                !input.unshifted.is_some_and(|plain| text.chars().eq([plain]))
            });
        self.key
            .set_action(match input.action {
                KeyAction::Press => key::Action::Press,
                KeyAction::Repeat => key::Action::Repeat,
                KeyAction::Release => key::Action::Release,
            })
            .set_key(KEYS.get(&input.code).copied().unwrap_or(Key::Unidentified))
            .set_mods(mods(modifiers))
            .set_consumed_mods(if shifts_text { Mods::SHIFT } else { Mods::empty() })
            .set_composing(false)
            .set_utf8(input.text.as_deref())
            .set_unshifted_codepoint(input.unshifted.unwrap_or('\0'));
        // The left Option key acts as Alt. The right one types characters.
        self.keys
            .set_options_from_terminal(terminal)
            .set_macos_option_as_alt(OptionAsAlt::Left);
        self.out.clear();
        self.out.reserve(LONGEST_REPORT);
        self.keys.encode_to_vec(&self.key, &mut self.out)?;
        Ok(&self.out)
    }

    pub fn pointer(
        &mut self,
        terminal: &Terminal<'_, '_>,
        size: Size,
        input: PointerInput,
    ) -> Result<&[u8]> {
        let button = match input.button {
            PointerButton::None => None,
            PointerButton::Left => Some(mouse::Button::Left),
            PointerButton::Middle => Some(mouse::Button::Middle),
            PointerButton::Right => Some(mouse::Button::Right),
        };
        let action = match input.action {
            PointerAction::Press => mouse::Action::Press,
            PointerAction::Move => mouse::Action::Motion,
            PointerAction::Release => mouse::Action::Release,
        };
        self.encode_pointer(terminal, size, input, action, button)
    }

    /// Programs see the wheel as presses of buttons four (up) and five (down).
    pub fn wheel(
        &mut self,
        terminal: &Terminal<'_, '_>,
        size: Size,
        up: bool,
        input: PointerInput,
    ) -> Result<&[u8]> {
        let button = if up { mouse::Button::Four } else { mouse::Button::Five };
        self.encode_pointer(terminal, size, input, mouse::Action::Press, Some(button))
    }

    fn encode_pointer(
        &mut self,
        terminal: &Terminal<'_, '_>,
        size: Size,
        input: PointerInput,
        action: mouse::Action,
        button: Option<mouse::Button>,
    ) -> Result<&[u8]> {
        self.mouse
            .set_options_from_terminal(terminal)
            .set_size(mouse::EncoderSize {
                screen_width: u32::from(size.cols) * u32::from(size.cell_width),
                screen_height: u32::from(size.rows) * u32::from(size.cell_height),
                cell_width: u32::from(size.cell_width),
                cell_height: u32::from(size.cell_height),
                padding_top: 0,
                padding_bottom: 0,
                padding_right: 0,
                padding_left: 0,
            })
            .set_any_button_pressed(input.button != PointerButton::None)
            .set_track_last_cell(true);
        self.pointer
            .set_action(action)
            .set_button(button)
            .set_mods(mods(input.modifiers))
            .set_position(mouse::Position { x: input.x as f32, y: input.y as f32 });
        self.out.clear();
        self.out.reserve(LONGEST_REPORT);
        self.mouse.encode_to_vec(&self.pointer, &mut self.out)?;
        Ok(&self.out)
    }
}

fn mods(modifiers: Modifiers) -> Mods {
    let mut mods = Mods::empty();
    mods.set(Mods::SHIFT, modifiers.shift);
    mods.set(Mods::ALT, modifiers.alt);
    mods.set(Mods::ALT_SIDE, modifiers.right_alt);
    mods.set(Mods::CTRL, modifiers.ctrl);
    mods
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_browser_names_of_keys() {
        for code in ["KeyA", "KeyZ", "Digit1", "Enter", "ArrowUp", "F12", "NumpadEnter", "Backquote"] {
            assert!(KEYS.contains_key(code), "{code}");
        }
    }

    const SIZE: Size = Size { cols: 200, rows: 100, cell_width: 10, cell_height: 20 };

    fn terminal(setup: &str) -> Terminal<'static, 'static> {
        let options = libghostty_vt::TerminalOptions { cols: 200, rows: 100, max_scrollback: 0 };
        let mut terminal = Terminal::new(options).unwrap();
        terminal.vt_write(setup.as_bytes());
        terminal
    }

    #[test]
    fn reports_the_pointer_after_a_short_report() {
        let terminal = terminal("\x1b[?1002h\x1b[?1006h");
        let mut encoder = InputEncoder::new().unwrap();
        let mut press = |x, y, action| {
            let modifiers = Modifiers { shift: false, alt: false, ctrl: false, right_alt: false };
            let input = PointerInput { action, button: PointerButton::Left, x, y, modifiers };
            String::from_utf8(encoder.pointer(&terminal, SIZE, input).unwrap().to_vec()).unwrap()
        };
        assert_eq!(press(5.0, 5.0, PointerAction::Press), "\x1b[<0;1;1M");
        assert_eq!(press(1505.0, 1505.0, PointerAction::Move), "\x1b[<32;151;76M");
    }

    #[test]
    fn reports_long_key_codes() {
        let terminal = terminal("\x1b[>31u");
        let mut encoder = InputEncoder::new().unwrap();
        let key = KeyInput {
            code: "KeyA".into(),
            action: KeyAction::Press,
            text: Some("A".into()),
            unshifted: Some('a'),
            modifiers: Modifiers { shift: true, alt: false, ctrl: false, right_alt: false },
        };
        for _ in 0..2 {
            assert_eq!(encoder.key(&terminal, &key).unwrap(), b"\x1b[97:65;2;65u");
        }
    }
}
