//! Finds text and links in lines of terminal output.

use libghostty_vt::unicode::codepoint_width;

/// A match on one row, in cells. `end` is the last cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub row: u32,
    pub start: u16,
    pub end: u16,
}

/// Every match of `query`, ignoring case unless the query has a capital letter.
pub fn find_all(lines: &str, query: &str) -> Vec<Match> {
    let match_case = query.chars().any(char::is_uppercase);
    let fold = |c: char| if match_case { c } else { c.to_lowercase().next().unwrap_or(c) };
    let query: Vec<char> = query.chars().map(fold).collect();
    if query.is_empty() {
        return Vec::new();
    }

    let mut matches = Vec::new();
    let mut line: Vec<char> = Vec::new();
    for (row, text) in lines.lines().enumerate() {
        line.clear();
        line.extend(text.chars().map(fold));
        let mut from = 0;
        while let Some(offset) = line[from..].windows(query.len()).position(|part| part == query) {
            let start = from + offset;
            let end = start + query.len();
            let first = cells(&line[..start]);
            matches.push(Match {
                row: row as u32,
                start: first,
                end: first + cells(&line[start..end]).saturating_sub(1),
            });
            from = end;
        }
    }
    matches
}

/// The end of the output, without the empty lines after it.
pub fn last_lines(lines: &str, most: usize) -> String {
    let lines: Vec<&str> = lines.trim_end().lines().collect();
    lines[lines.len().saturating_sub(most)..].join("\n")
}

fn cells(chars: &[char]) -> u16 {
    chars.iter().map(|c| u16::from(codepoint_width(*c))).sum()
}

/// The web address around position `at`, with the positions of its ends.
pub fn link_at(line: &[char], at: usize) -> Option<(String, usize, usize)> {
    const SCHEMES: [&str; 2] = ["https://", "http://"];
    let is_boundary = |c: char| c.is_whitespace() || c == '\0' || "\"'<>`|{}".contains(c);
    if is_boundary(*line.get(at)?) {
        return None;
    }
    let word_start = line[..at].iter().rposition(|c| is_boundary(*c)).map_or(0, |i| i + 1);
    let word_end = line[at..].iter().position(|c| is_boundary(*c)).map_or(line.len(), |i| at + i);
    let word: String = line[word_start..word_end].iter().collect();

    let offset = SCHEMES.iter().filter_map(|scheme| word.find(scheme)).min()?;
    let start = word_start + word[..offset].chars().count();
    let mut url = &word[offset..];
    // Punctuation after an address belongs to the sentence around it.
    loop {
        let trimmed = url.trim_end_matches(['.', ',', ';', ':', '!', '?']);
        let unbalanced = |open: char, close: char| {
            trimmed.ends_with(close) && trimmed.matches(close).count() > trimmed.matches(open).count()
        };
        let next = if unbalanced('(', ')') || unbalanced('[', ']') {
            &trimmed[..trimmed.len() - 1]
        } else {
            trimmed
        };
        if next == url {
            break;
        }
        url = next;
    }
    let end = start + url.chars().count();
    ((start..end).contains(&at) && !SCHEMES.contains(&url)).then(|| (url.to_owned(), start, end - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(line: &str, at: usize) -> Option<String> {
        link_at(&line.chars().collect::<Vec<_>>(), at).map(|(url, ..)| url)
    }

    #[test]
    fn finds_matches_and_counts_wide_characters_as_two_cells() {
        let found = find_all("one Two\n日本 two two", "two");
        assert_eq!(
            found,
            [
                Match { row: 0, start: 4, end: 6 },
                Match { row: 1, start: 5, end: 7 },
                Match { row: 1, start: 9, end: 11 },
            ]
        );
    }

    #[test]
    fn a_capital_letter_makes_the_search_exact() {
        assert_eq!(find_all("two Two", "Two").len(), 1);
    }

    #[test]
    fn links_end_before_the_punctuation_of_the_sentence() {
        assert_eq!(link("(see https://a.io/x).", 8).as_deref(), Some("https://a.io/x"));
        assert_eq!(
            link("https://a.io/b_(c), ok", 3).as_deref(),
            Some("https://a.io/b_(c)")
        );
        assert_eq!(link("see https://a.io", 1), None);
        assert_eq!(link("https://", 1), None);
    }
}
