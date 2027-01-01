//! Takes out of a breaking report what can belong to the user: paths, addresses and quoted text.

/// Where the page of the app itself comes from. Its places say what broke.
const OWN: [&str; 4] = ["tauri://localhost", "http://tauri.localhost", "https://tauri.localhost", "http://localhost:1420"];

pub fn scrub(text: &str) -> String {
    // Quoted text can have line breaks, so it goes first.
    let mut text = without_quoted(text, '"', '"');
    text = without_quoted(&text, '`', '`');
    text = without_quoted(&text, '\u{201c}', '\u{201d}');
    text.split('\n').map(scrub_line).collect::<Vec<_>>().join("\n")
}

/// From the first mark to the last one, because what is quoted can have such marks itself.
fn without_quoted(text: &str, open: char, close: char) -> String {
    let Some(start) = text.find(open) else { return text.to_owned() };
    let after = start + open.len_utf8();
    let rest = text[after..].rfind(close).map_or("", |end| &text[after + end + close.len_utf8()..]);
    format!("{}<text>{rest}", &text[..start])
}

fn scrub_line(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    let mut before = ' ';
    while let Some(first) = rest.chars().next() {
        if let Some(own) = OWN.iter().find(|own| rest.starts_with(**own)) {
            let end = own.len() + rest[own.len()..].find([' ', ')']).unwrap_or(rest.len() - own.len());
            out.push_str(&rest[..end]);
            rest = &rest[end..];
            before = ' ';
            continue;
        }
        let is_start = !before.is_alphanumeric();
        if is_start && is_address(rest) {
            out.push_str("<address>");
            rest = &rest[rest.find([' ', ')']).unwrap_or(rest.len())..];
            before = ' ';
            continue;
        }
        if is_start && is_path(rest) {
            out.push_str("<path>");
            // A folder can have spaces in its name, so only what ends a path for sure ends it.
            rest = &rest[rest.find(": ").unwrap_or(rest.len())..];
            before = ' ';
            continue;
        }
        out.push(first);
        before = first;
        rest = &rest[first.len_utf8()..];
    }
    out
}

fn is_address(text: &str) -> bool {
    let scheme = text.find(|letter: char| !letter.is_ascii_alphanumeric() && !"+-.".contains(letter)).unwrap_or(0);
    scheme > 0 && text[scheme..].starts_with("://")
}

fn is_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    let is_named = |at: usize| bytes.get(at).is_some_and(|byte| !byte.is_ascii_whitespace());
    (bytes[0] == b'/' && is_named(1))
        || text.starts_with("~/")
        || text.starts_with("\\\\")
        || (bytes[0].is_ascii_alphabetic() && bytes.get(1) == Some(&b':') && matches!(bytes.get(2), Some(b'\\' | b'/')))
}

/// The end of the path of a source file. Its beginning is a folder of who built the app.
pub fn source_file(path: &str) -> String {
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    parts[parts.len().saturating_sub(3)..].join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_out_what_belongs_to_the_user() {
        for (text, clean) in [
            ("Could not read /Users/ana/My Project/a.ts: No such file", "Could not read <path>: No such file"),
            ("Could not open ~/work/secret", "Could not open <path>"),
            (r"Could not open C:\Users\Ana\a b.txt: denied", "Could not open <path>: denied"),
            (r"At \\server\share", "At <path>"),
            ("open (file:///Users/ana/a.ts)", "open (<address>)"),
            ("Failed to load https://ana.example/token=1 now", "Failed to load <address> now"),
            ("Unexpected token, \"my \"own\" words\n/Users/x\" is not valid JSON", "Unexpected token, <text> is not valid JSON"),
            ("byte index 1 is not a char boundary of `my words", "byte index 1 is not a char boundary of <text>"),
            ("Kein Zugriff auf \u{201c}Geheim\u{201d}", "Kein Zugriff auf <text>"),
        ] {
            assert_eq!(scrub(text), clean);
        }
    }

    #[test]
    fn keeps_what_says_where_it_broke() {
        for text in [
            "undefined is not an object (evaluating 'a.b')",
            "send@tauri://localhost/assets/index-Cx1.js:12:345\nrun@tauri://localhost/assets/index-Cx1.js:1:2",
            "    at send (http://tauri.localhost/assets/index.js:1:2)",
            "index out of bounds: the len is 3 but the index is 7 and 4 / 2",
        ] {
            assert_eq!(scrub(text), text);
        }
        assert_eq!(source_file("/Users/ana/.cargo/registry/vte-1.0/src/ansi.rs"), "vte-1.0/src/ansi.rs");
        assert_eq!(source_file("src/lib.rs"), "src/lib.rs");
    }
}
