//! The Kraken logo, drawn in the terminal when it opens.

/// The logo at 32 columns by 11 rows, from `banner.png`.
const LOGO: [&str; 11] = [
    "         ▄▀█  ▄▄▄▄   ▄▄▄▄▄▄▄▄",
    "       ▄█ ▄▄███████  █ ▄█ ██▀",
    " ▄█▄▄   ▀█▄  ██████  █▄▀█▄█ ▄",
    " █▀  █▄  ▄█▀ ▀████▀  ██▄ ▀▄█▀█▄",
    "█  ▀██▀ ▄██  ████ █▄▄██▀ ▄▀ █▄█▄",
    "▀▀▀▀▀██▄▄▀▀██▄█████▀▀█▄  ▀▀▀▀▄██",
    "      ▀▀▀▀▀██▀██▀██▄▄▀██▄▄▄▀▀▀",
    "   ▄█▀█▄ ▄█▀▄█▀   ██ ▀ █▄▄███",
    "   █▄ ▄▀▄█ ▄▀▄▄   █▀  ▀█▄▀▄█▀",
    "    ▀████▀ ▀█▄█  █▄▄▄▄  ▀██",
    "       ▀           ██▀",
];

/// The logo as plain text, centered in a terminal of `columns` cells.
pub fn banner(columns: u16) -> String {
    let pad = " ".repeat(columns.saturating_sub(32) as usize / 2);
    let mut text = String::new();
    for line in LOGO {
        text.push_str(&pad);
        text.push_str(line);
        text.push('\n');
    }
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_the_logo_centered() {
        let text = banner(80);
        assert_eq!(text.lines().count(), LOGO.len() + 1);
        assert!(text.lines().next().unwrap().starts_with("        "));
        assert!(text.contains('▀'));
    }

    #[test]
    fn the_banner_is_centered_in_the_engine() {
        use libghostty_vt::{
            Terminal, TerminalOptions,
            render::{CellIterator, RenderState, RowIterator},
        };
        let mut terminal = Terminal::new(TerminalOptions { cols: 79, rows: 20, max_scrollback: 0 }).unwrap();
        terminal.vt_write(banner(79).as_bytes());
        let mut state = RenderState::new().unwrap();
        let snapshot = state.update(&terminal).unwrap();
        let mut rows = RowIterator::new().unwrap();
        let mut cells = CellIterator::new().unwrap();
        let mut rows = rows.update(&snapshot).unwrap();
        let row = rows.next().unwrap();
        let mut cells = cells.update(row).unwrap();
        let mut first = None;
        for x in 0..79 {
            let cell = cells.next().unwrap();
            let mut buf = vec!['\0'; cell.graphemes_len().unwrap()];
            cell.graphemes_buf(&mut buf).unwrap();
            if !buf.is_empty() && buf != [' '] {
                first = Some((x, buf));
                break;
            }
        }
        assert_eq!(first, Some((32, vec!['▄'])));
    }
}
