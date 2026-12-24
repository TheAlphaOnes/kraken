//! Looks for text in the files of a project, but not in those that Git ignores.

use std::{
    fs,
    path::Path,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

use super::files;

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

    let (next, count) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let found = Mutex::new(Vec::new());
    let workers = thread::available_parallelism().map_or(4, |count| count.get().min(8));
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while count.load(Ordering::Relaxed) < MOST_MATCHES && !is_stale() {
                    let Some(path) = paths.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
                    let matches = search_file(&root.join(path), &pattern);
                    if matches.is_empty() {
                        continue;
                    }
                    count.fetch_add(matches.len(), Ordering::Relaxed);
                    let matches = Matches { path: path.clone(), matches };
                    found.lock().unwrap_or_else(PoisonError::into_inner).push(matches);
                }
            });
        }
    });

    let mut files = found.into_inner().unwrap_or_else(PoisonError::into_inner);
    files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    let is_cut = count.into_inner() >= MOST_MATCHES || files.iter().any(|file| file.matches.len() == MOST_PER_FILE);
    Ok(Found { files, is_cut })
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
    fn shortens_long_lines() {
        let line = format!("{}needle{}", "é".repeat(500), "x".repeat(500));
        let start = line.find("needle").unwrap();
        let found = describe(1, &line, start, start + 6);
        assert_eq!((found.column, found.length), (500, 6));
        assert_eq!(found.before.chars().count(), BEFORE + 2);
        assert_eq!(found.after.len(), LONGEST_LINE);
    }
}
