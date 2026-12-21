//! Turns what a tool did into text that is short enough to show.

use std::path::Path;

use super::protocol::Preview;

const LONGEST: usize = 20_000;
/// Unchanged lines shown around a change.
const CONTEXT: usize = 3;

impl Preview {
    pub fn plain(text: &str) -> Option<Self> {
        Self::new(text, None)
    }

    pub fn diff(text: &str) -> Option<Self> {
        Self::new(text, Some("diff".to_owned()))
    }

    /// The content of a file, in the language of its name.
    pub fn file(path: &str, content: &str) -> Option<Self> {
        let extension = Path::new(path).extension();
        Self::new(content, extension.map(|name| name.to_string_lossy().into_owned()))
    }

    fn new(text: &str, language: Option<String>) -> Option<Self> {
        let text = text.trim_end();
        (!text.trim().is_empty()).then(|| Self { output: shorten(text), language })
    }
}

fn shorten(text: &str) -> String {
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}\n… (shortened)", &text[..end]),
        None => text.to_owned(),
    }
}

/// The changed lines between two versions of a text, as one block.
pub fn changes(old: &str, new: &str) -> String {
    let (old, new): (Vec<_>, Vec<_>) = (old.lines().collect(), new.lines().collect());
    let same = |pairs: &mut dyn Iterator<Item = (&&str, &&str)>| pairs.take_while(|(a, b)| a == b).count();
    let start = same(&mut old.iter().zip(&new));
    let end = same(&mut old[start..].iter().rev().zip(new[start..].iter().rev()));

    let before = &old[start.saturating_sub(CONTEXT)..start];
    let after = &old[old.len() - end..(old.len() - end + CONTEXT).min(old.len())];
    marked(" ", before)
        .chain(marked("-", &old[start..old.len() - end]))
        .chain(marked("+", &new[start..new.len() - end]))
        .chain(marked(" ", after))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn marked<'a>(mark: &'a str, lines: &'a [&str]) -> impl Iterator<Item = String> + 'a {
    lines.iter().map(move |line| format!("{mark}{line}"))
}

/// A path as the user knows it: from the project folder, when it is inside.
pub fn short_path(root: &Path, path: &str) -> String {
    match Path::new(path).strip_prefix(root) {
        Ok(inside) if !inside.as_os_str().is_empty() => inside.to_string_lossy().into_owned(),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_only_the_changed_lines() {
        let old = "a\nb\nc\nd\ne\nf\ng\nh\ni";
        assert_eq!(changes(old, &old.replace('e', "E\nE2")), " b\n c\n d\n-e\n+E\n+E2\n f\n g\n h");
        assert_eq!(changes("", "new\nfile"), "+new\n+file");
        assert_eq!(changes("x\nx", "x\nx\nx"), " x\n x\n+x");
    }

    #[test]
    fn shortens_paths_and_long_text() {
        let root = Path::new("/work/app");
        assert_eq!(short_path(root, "/work/app/src/a.rs"), "src/a.rs");
        assert_eq!(short_path(root, "/etc/hosts"), "/etc/hosts");
        let long = Preview::plain(&"é".repeat(LONGEST + 5)).unwrap().output;
        assert!(long.ends_with("(shortened)"));
        assert_eq!(Preview::plain(" \n"), None);
    }
}
