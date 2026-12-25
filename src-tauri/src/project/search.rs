//! Looks for text in the files of a project, but not in those that Git ignores,
//! and in what was said in its chats.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

use super::{
    files,
    kraken::{self, Shelf},
};

const MOST_MATCHES: usize = 1000;
const MOST_PER_FILE: usize = 100;
/// Larger ones are data or were made by a program.
const LARGEST_FILE: u64 = 2 * 1024 * 1024;
const LONGEST_QUERY: usize = 1000;
/// Letters to show before a match in a long line, and in all.
const BEFORE: usize = 40;
const LONGEST_LINE: usize = 240;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    text: String,
    matches_case: bool,
    whole_word: bool,
    is_pattern: bool,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    /// From 1.
    line: usize,
    /// Where it starts in the line and how long it is, counted as JavaScript does.
    column: usize,
    length: usize,
    /// The line around the match, in three parts.
    before: String,
    found: String,
    after: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Matches {
    path: String,
    matches: Vec<Match>,
}

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    files: Vec<Matches>,
    /// There is more than what is listed.
    is_cut: bool,
}

/// `is_stale` ends a search that nobody waits for any more.
pub fn search(root: &Path, query: &Query, is_stale: impl Fn() -> bool + Sync) -> Result<Found, String> {
    let pattern = compile(query)?;
    let mut paths = files::all(root);
    paths.sort_unstable();

    let count = AtomicUsize::new(0);
    let is_over = || count.load(Ordering::Relaxed) >= MOST_MATCHES || is_stale();
    let mut files = at_once(&paths, is_over, |path| {
        let matches = search_file(&root.join(path), &pattern);
        count.fetch_add(matches.len(), Ordering::Relaxed);
        (!matches.is_empty()).then(|| Matches { path: path.clone(), matches })
    });
    files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    let is_cut = count.into_inner() >= MOST_MATCHES || files.iter().any(|file| file.matches.len() == MOST_PER_FILE);
    Ok(Found { files, is_cut })
}

/// Does the same with many files, a few at a time. What it finds has no order.
fn at_once<T: Sync, R: Send>(
    items: &[T],
    is_over: impl Fn() -> bool + Sync,
    work: impl Fn(&T) -> Option<R> + Sync,
) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    let workers = thread::available_parallelism().map_or(4, |count| count.get().min(8));
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while !is_over() {
                    let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
                    let Some(result) = work(item) else { continue };
                    found.lock().unwrap_or_else(PoisonError::into_inner).push(result);
                }
            });
        }
    });
    found.into_inner().unwrap_or_else(PoisonError::into_inner)
}

/// The last place in a chat with the words that somebody looks for.
#[derive(Debug, Serialize, PartialEq)]
pub struct Said {
    /// The name of its file.
    chat: String,
    #[serde(rename = "match")]
    place: Match,
}

/// A line of a chat file, as far as the page shows it as text. The work of an agent is folded there.
#[derive(Deserialize)]
#[serde(tag = "role", rename_all = "camelCase")]
enum Message {
    User { content: Vec<Piece> },
    Agent { parts: Vec<Part> },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Piece {
    Text(String),
    Mention { label: String },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Part {
    Text { text: String },
    #[serde(other)]
    Work,
}

/// Looks in the messages of all chats of these projects, also in those that were put away.
pub fn search_chats(roots: &[PathBuf], text: &str, is_stale: impl Fn() -> bool + Sync) -> Result<Vec<Said>, String> {
    let query = |text: &str| Query { text: text.into(), matches_case: false, whole_word: false, is_pattern: false };
    let pattern = compile(&query(text))?;
    // The same words as they are in the file. Most lines do not have them, and need no reading.
    let written = serde_json::Value::from(text).to_string();
    let written = compile(&query(&written[1..written.len() - 1]))?;

    let mut chats = Vec::new();
    for root in roots {
        chats.extend(kraken::list(root, Shelf::Chats)?.into_iter().map(|item| (root, item.name)));
    }
    Ok(at_once(&chats, is_stale, |(root, chat)| {
        // One that cannot be read tells so when it is opened.
        let file = kraken::read(root, Shelf::Chats, chat).ok()?;
        let place = file.text.lines().rev().filter(|line| written.is_match(line)).find_map(|line| last_in(line, &pattern))?;
        Some(Said { chat: chat.clone(), place })
    }))
}

/// The first line of a chat file is no message, and has none.
fn last_in(message: &str, pattern: &Regex) -> Option<Match> {
    let texts: Vec<String> = match serde_json::from_str(message).ok()? {
        Message::User { content } => content
            .into_iter()
            .map(|piece| match piece {
                Piece::Text(text) | Piece::Mention { label: text } => text,
            })
            .collect(),
        Message::Agent { parts } => parts
            .into_iter()
            .filter_map(|part| match part {
                Part::Text { text } => Some(text),
                Part::Work => None,
            })
            .collect(),
    };
    texts.iter().rev().find_map(|text| {
        text.lines().enumerate().collect::<Vec<_>>().into_iter().rev().find_map(|(index, line)| {
            let found = pattern.find_iter(line).last()?;
            Some(describe(index + 1, line, found.start(), found.end()))
        })
    })
}

fn compile(query: &Query) -> Result<Regex, String> {
    if query.text.len() > LONGEST_QUERY {
        return Err("The search text is too long.".into());
    }
    let text = if query.is_pattern { query.text.clone() } else { regex::escape(&query.text) };
    // Not \b on both sides, because that never matches next to a sign such as `$`.
    let text = if query.whole_word {
        format!(r"(?:\b{{start-half}})(?:{text})(?:\b{{end-half}})")
    } else {
        text
    };
    RegexBuilder::new(&text)
        .case_insensitive(!query.matches_case)
        .multi_line(true)
        .build()
        .map_err(|_| "This pattern is not complete or not valid.".into())
}

/// Files that cannot be read as text have no matches.
fn search_file(path: &Path, pattern: &Regex) -> Vec<Match> {
    let is_small = fs::metadata(path).is_ok_and(|details| details.len() <= LARGEST_FILE);
    let Some(bytes) = is_small.then(|| fs::read(path).ok()).flatten() else { return Vec::new() };
    if bytes.contains(&0) {
        return Vec::new();
    }
    let Ok(text) = String::from_utf8(bytes) else { return Vec::new() };
    if !pattern.is_match(&text) {
        return Vec::new();
    }
    text.lines()
        .enumerate()
        .flat_map(|(index, line)| {
            pattern
                .find_iter(line)
                .filter(|found| !found.is_empty())
                .map(move |found| describe(index + 1, line, found.start(), found.end()))
        })
        .take(MOST_PER_FILE)
        .collect()
}

fn describe(line: usize, text: &str, start: usize, end: usize) -> Match {
    let units = |text: &str| text.encode_utf16().count();
    let (before, found, after) = (&text[..start], &text[start..end], &text[end..]);
    let shown = before.trim_start();
    let cut = shown.char_indices().rev().nth(BEFORE).map(|(index, _)| &shown[index..]);
    Match {
        line,
        column: units(before),
        length: units(found),
        before: cut.map_or_else(|| shown.to_owned(), |cut| format!("…{cut}")),
        found: found.chars().take(LONGEST_LINE).collect(),
        after: after.trim_end().chars().take(LONGEST_LINE).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(text: &str) -> Query {
        Query { text: text.into(), matches_case: false, whole_word: false, is_pattern: false }
    }

    fn places(root: &Path, query: &Query) -> Vec<(String, usize, usize)> {
        let found = search(root, query, || false).unwrap();
        found
            .files
            .into_iter()
            .flat_map(|file| file.matches.into_iter().map(move |found| (file.path.clone(), found.line, found.column)))
            .collect()
    }

    #[test]
    fn finds_text_in_files_that_git_does_not_ignore() {
        let root = std::env::temp_dir().join(format!("kraken-search-{}", std::process::id()));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join(".gitignore"), "secret.txt").unwrap();
        fs::write(root.join("secret.txt"), "port").unwrap();
        fs::write(root.join("picture.png"), b"port\0").unwrap();
        fs::write(root.join("src/a.ts"), "const port = 1;\r\n  // 😀 Port and portal, $port\r\n").unwrap();

        let at = |line, column| ("src/a.ts".to_owned(), line, column);
        assert_eq!(places(&root, &query("port")), [at(1, 6), at(2, 8), at(2, 17), at(2, 26)]);
        assert_eq!(places(&root, &Query { matches_case: true, ..query("Port") }), [at(2, 8)]);
        assert_eq!(places(&root, &Query { whole_word: true, ..query("port") }), [at(1, 6), at(2, 8), at(2, 26)]);
        assert_eq!(places(&root, &Query { whole_word: true, ..query("$port") }), [at(2, 25)]);
        assert_eq!(places(&root, &Query { is_pattern: true, ..query("^const") }), [at(1, 0)]);
        assert_eq!(places(&root, &query("(")), []);
        assert!(search(&root, &Query { is_pattern: true, ..query("(") }, || false).is_err());
        assert_eq!(search(&root, &query("port"), || true).unwrap(), Found::default());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn finds_what_was_said_last_in_a_chat() {
        let root = std::env::temp_dir().join(format!("kraken-said-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let write = |name: &str, lines: &[&str]| {
            kraken::write(&root, Shelf::Chats, name, &lines.join("\n"), None).unwrap();
        };
        write("one", &[
            r#"{"version":1,"title":"Only a title"}"#,
            r#"{"role":"user","content":["Look at ",{"kind":"file","id":"a.ts","label":"a.ts"}," and \"Ports\""],"attachments":[]}"#,
            r#"{"role":"agent","parts":[{"type":"tool","output":"hidden"},{"type":"text","text":"First port.\nThe port is 1420."}]}"#,
        ]);
        write("two", &[r#"{"version":1,"title":"Other"}"#, r#"{"role":"user","content":["Hello"],"attachments":[]}"#]);
        let roots = [root.clone()];
        let find = |text: &str| -> Vec<(String, String, String)> {
            let found = search_chats(&roots, text, || false).unwrap();
            found.into_iter().map(|said| (said.chat, said.place.before, said.place.found)).collect()
        };
        let one = |before: &str, found: &str| vec![("one".to_owned(), before.to_owned(), found.to_owned())];
        assert_eq!(find("PORT"), one("The ", "port"));
        assert_eq!(find("and \"ports\""), one("", "and \"Ports\""));
        assert_eq!(find("A.ts"), one("", "a.ts"));
        assert_eq!(find("hidden"), []);
        assert_eq!(find("title"), []);
        assert_eq!(find("hello").len(), 1);
        assert_eq!(search_chats(&roots, "port", || true).unwrap(), []);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn shortens_long_lines() {
        let line = format!("{}needle{}", "é".repeat(500), "x".repeat(500));
        let start = line.find("needle").unwrap();
        let found = describe(1, &line, start, start + 6);
        assert_eq!((found.column, found.length), (500, 6));
        assert_eq!(found.before.chars().count(), BEFORE + 2);
        assert_eq!(found.after.len(), LONGEST_LINE);
    }
}
