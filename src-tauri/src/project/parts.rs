//! Parts of the changes in one file, for a commit or to discard them. A part is a hunk of
//! the patch that the page showed. When the file has another patch by now, nothing is
//! guessed: the user has to look again.

use std::path::Path;

use serde::Deserialize;
use tauri::State;

use super::{
    Projects,
    git::{self, Index, first_line, lines},
    publish, unfinished, with_root,
};

/// Some hunks of one file.
#[derive(Clone, Debug, Deserialize)]
pub struct Part {
    pub(super) path: String,
    /// As the page read it.
    patch: String,
    /// Their places in the patch, from 0.
    hunks: Vec<usize>,
}

struct Hunk<'a> {
    old: (usize, usize),
    new: (usize, usize),
    /// From the end of the numbers on, with all its lines.
    rest: &'a [u8],
}

impl Part {
    /// A patch with these hunks alone. In `reverse`, it is for a file that has all of them.
    pub(super) fn chosen(&self, root: &Path, reverse: bool) -> Result<Vec<u8>, String> {
        let now = git::patch_bytes(root, &self.path, &git::last_commit(root)?)?;
        if String::from_utf8_lossy(&now) != self.patch {
            return Err(format!("“{}” changed since you chose its parts. Look at it again.", self.path));
        }
        let (head, hunks) = read(&now).ok_or_else(|| format!("“{}” can only be taken as a whole.", self.path))?;
        if self.hunks.is_empty() || self.hunks.iter().any(|hunk| *hunk >= hunks.len()) {
            return Err(format!("Choose the parts of “{}”.", self.path));
        }
        let mut patch = head.to_vec();
        let mut shift = 0;
        for (_, hunk) in hunks.iter().enumerate().filter(|(i, _)| self.hunks.contains(i)) {
            let ((old, before), (new, after)) = (hunk.old, hunk.new);
            // Git begins to look at these lines, so they must be right without the hunks that are left out.
            // One without lines stands after the line of its number.
            let empty = isize::from(before == 0) - isize::from(after == 0);
            let (old, new) = if reverse {
                (new.saturating_add_signed(-empty - shift), new)
            } else {
                (old, old.saturating_add_signed(empty + shift))
            };
            patch.extend(format!("@@ -{old},{before} +{new},{after} @@").into_bytes());
            patch.extend(hunk.rest);
            shift += after as isize - before as isize;
        }
        Ok(patch)
    }

    fn is_whole(&self) -> bool {
        read(self.patch.as_bytes()).is_none_or(|(_, hunks)| (0..hunks.len()).all(|hunk| self.hunks.contains(&hunk)))
    }
}

/// `None` when there is more than one file in it, such as a link that takes the place of a file.
fn read(patch: &[u8]) -> Option<(&[u8], Vec<Hunk<'_>>)> {
    let mut starts = Vec::new();
    let mut at = 0;
    for line in patch.split_inclusive(|byte| *byte == b'\n') {
        if line.starts_with(b"@@ -") {
            starts.push(at);
        } else if !starts.is_empty() && line.starts_with(b"diff ") {
            return None;
        }
        at += line.len();
    }
    let ends = starts.iter().skip(1).copied().chain([patch.len()]);
    let hunks = starts.iter().zip(ends).map(|(start, end)| read_hunk(&patch[*start..end])).collect::<Option<_>>()?;
    Some((&patch[..*starts.first()?], hunks))
}

/// `@@ -1,2 +1,3 @@ and more`
fn read_hunk(hunk: &[u8]) -> Option<Hunk<'_>> {
    let end = hunk.windows(3).position(|part| part == b" @@")? + 3;
    let numbers = std::str::from_utf8(&hunk[4..end - 3]).ok()?;
    let (old, new) = numbers.split_once(" +")?;
    let range = |text: &str| -> Option<(usize, usize)> {
        let (start, count) = text.split_once(',').unwrap_or((text, "1"));
        Some((start.parse().ok()?, count.parse().ok()?))
    };
    Some(Hunk { old: range(old)?, new: range(new)?, rest: &hunk[end..] })
}

/// What `git commit` would take, with only parts of some files. The index of the user stays as it is.
pub(super) fn index_of(root: &Path, paths: &[String], parts: &[Part]) -> Result<Index, String> {
    let index = Index::copy(root)?;
    // Begins at the last commit, and keeps what Git knows about the unchanged files.
    git::run(root, Some(&index), &["read-tree", "--reset", &git::last_commit(root)?], b"")?;
    let whole: Vec<_> = paths.iter().filter(|path| !parts.iter().any(|part| part.path == **path)).cloned().collect();
    git::run_for(
        git::LONG_PATIENCE,
        root,
        Some(&index),
        &["update-index", "-z", "--add", "--remove", "--replace", "--stdin"],
        &lines(&whole),
    )?;
    for part in parts {
        apply(root, Some(&index), &["--cached"], &part.chosen(root, false)?)?;
    }
    Ok(index)
}

/// The names in the patch begin at the project, which can be a folder of the repository.
fn apply(root: &Path, index: Option<&Index>, how: &[&str], patch: &[u8]) -> Result<(), String> {
    let folder = format!("--directory={}", first_line(&git::run(root, None, &["rev-parse", "--show-prefix"], b"")?));
    let args = [&["apply", "--whitespace=nowarn", &folder], how, &["-"]].concat();
    git::run(&git::top(root)?, index, &args, patch).map(drop)
}

/// Takes these hunks out of the file. Returns a snapshot from just before, to take it back.
pub fn discard(root: &Path, part: &Part) -> Result<String, String> {
    if part.is_whole() {
        // Still only what the user saw.
        part.chosen(root, true)?;
        return publish::discard(root, std::slice::from_ref(&part.path));
    }
    unfinished::expect_finished(root)?;
    let patch = part.chosen(root, true)?;
    let before = git::snapshot_with(root, &[&part.path].into())?.ok_or(git::NO_GIT)?;
    apply(root, None, &["--reverse"], &patch)?;
    // They can be staged, and would come back with the next commit in a terminal.
    publish::unstage(root, std::slice::from_ref(&part.path))?;
    Ok(before)
}

#[tauri::command]
pub async fn git_discard_part(projects: State<'_, Projects>, project: String, part: Part) -> Result<String, String> {
    with_root(projects, project, move |root| discard(root, &part)).await
}

#[cfg(all(test, unix))]
mod tests {
    use std::fs;

    use super::{
        super::{
            git::{patch, put_back, tests::Repo},
            publish::{commit, outline, tests::{hook, ready}},
        },
        *,
    };

    fn numbers(change: impl Fn(usize) -> Option<String>) -> String {
        (1..=60).filter_map(|n| change(n).or_else(|| Some(format!("line {n}")))).map(|line| if line.is_empty() { line } else { line + "\n" }).collect()
    }

    /// Four hunks: two lines more, a changed one, a removed one, and one at the end.
    fn changed(repo: &Repo) -> String {
        repo.write("app/a.txt", &numbers(|_| None));
        repo.commit();
        let text = numbers(|n| match n {
            3 => Some("line 3\nnew\nnew too".into()),
            20 => Some("changed".into()),
            35 => Some(String::new()),
            60 => Some("line 60\nlast".into()),
            _ => None,
        });
        repo.write("app/a.txt", &text);
        text
    }

    fn part(root: &Path, path: &str, hunks: &[usize]) -> Part {
        Part { path: path.into(), patch: patch(root, path).unwrap(), hunks: hunks.to_vec() }
    }

    #[test]
    fn commits_only_the_chosen_hunks() {
        let repo = ready("parts");
        let root = repo.root();
        // The page and Git must agree on the patch, whatever the user prefers.
        repo.git(&["config", "diff.noprefix", "true"]);
        let text = changed(&repo);
        repo.write("outside.txt", "staged by the user\n");
        repo.git(&["add", "outside.txt"]);
        repo.write("app/new.txt", "new\n");
        fs::remove_file(root.join("src/b.txt")).unwrap();
        let paths = ["a.txt", "new.txt", "src/b.txt"].map(str::to_owned);
        let chosen = part(&root, "a.txt", &[1, 3]);
        let told = outline(&root, &paths, std::slice::from_ref(&chosen)).unwrap();
        assert!(told.patch.contains("+last") && told.patch.contains("+new\n") && !told.patch.contains("+new too"));
        commit(&root, "main", &paths, &[chosen], "x").unwrap();
        let expected = numbers(|n| match n {
            20 => Some("changed".into()),
            60 => Some("line 60\nlast".into()),
            _ => None,
        });
        assert_eq!(repo.git(&["show", "HEAD:app/a.txt"]), expected);
        assert_eq!(repo.git(&["show", "--no-renames", "--format=", "--name-status", "HEAD"]), "M\tapp/a.txt\nA\tapp/new.txt\nD\tapp/src/b.txt\n");
        assert_eq!(repo.read("app/a.txt").unwrap(), text, "the file stays");
        assert_eq!(repo.git(&["status", "--porcelain"]), " M app/a.txt\nM  outside.txt\n");
        // The others go into the next one.
        commit(&root, "main", &paths[..1], &[part(&root, "a.txt", &[0, 1])], "x").unwrap();
        assert_eq!(repo.git(&["show", "HEAD:app/a.txt"]), text);
    }

    #[test]
    fn refuses_a_file_that_changed_meanwhile() {
        let repo = ready("parts-stale");
        let root = repo.root();
        changed(&repo);
        let old = part(&root, "a.txt", &[0]);
        repo.write("app/a.txt", &format!("first\n{}", repo.read("app/a.txt").unwrap()));
        let head = repo.git(&["rev-parse", "HEAD"]);
        let paths = ["a.txt".to_owned()];
        assert!(commit(&root, "main", &paths, &[old.clone()], "x").unwrap_err().contains("changed since"));
        assert!(discard(&root, &old).unwrap_err().contains("changed since"));
        for hunks in [&[][..], &[9]] {
            assert!(commit(&root, "main", &paths, &[part(&root, "a.txt", hunks)], "x").is_err());
        }
        hook(&repo, "pre-commit", "#!/bin/sh\ngit diff --cached --name-only > seen\nexit 1\n");
        repo.git(&["add", "app/a.txt"]);
        let status = repo.git(&["status", "--porcelain"]);
        assert!(commit(&root, "main", &paths, &[part(&root, "a.txt", &[0])], "x").is_err());
        assert_eq!(repo.read("seen").unwrap(), "app/a.txt\n", "the hook sees what is committed");
        fs::remove_file(repo.0.join("seen")).unwrap();
        assert_eq!((repo.git(&["rev-parse", "HEAD"]), repo.git(&["status", "--porcelain"])), (head, status));
    }

    #[test]
    fn a_hook_can_change_what_is_committed() {
        let repo = ready("parts-hook");
        let root = repo.root();
        changed(&repo);
        hook(&repo, "pre-commit", "#!/bin/sh\necho formatted > app/src/b.txt\ngit add app/src/b.txt\n");
        commit(&root, "main", &["a.txt".to_owned()], &[part(&root, "a.txt", &[0])], "x").unwrap();
        assert_eq!(repo.git(&["show", "HEAD:app/src/b.txt"]), "formatted\n");
        assert!(repo.git(&["show", "HEAD:app/a.txt"]).contains("new too"));
    }

    #[test]
    fn discards_a_hunk_and_takes_it_back() {
        let repo = ready("parts-discard");
        let root = repo.root();
        let text = changed(&repo);
        repo.git(&["add", "app/a.txt"]);
        let before = discard(&root, &part(&root, "a.txt", &[0, 2])).unwrap();
        let expected = numbers(|n| match n {
            20 => Some("changed".into()),
            60 => Some("line 60\nlast".into()),
            _ => None,
        });
        assert_eq!(repo.read("app/a.txt").unwrap(), expected);
        assert_eq!(repo.git(&["status", "--porcelain"]), " M app/a.txt\n", "nothing discarded stays staged");
        let back = serde_json::from_value(serde_json::json!([{ "path": "a.txt", "tree": before }])).unwrap();
        put_back(&root, back).unwrap();
        assert_eq!(repo.read("app/a.txt").unwrap(), text);
        discard(&root, &part(&root, "a.txt", &[0, 1, 2, 3])).unwrap();
        assert_eq!(repo.git(&["status", "--porcelain"]), "");
    }

    #[test]
    fn finds_the_right_one_of_equal_places() {
        let repo = ready("parts-equal");
        let root = repo.root();
        let block = "{\n  a\n  b\n  c\n  d\n  e\n  f\n}\n";
        repo.write("app/a.txt", &block.repeat(12));
        repo.commit();
        // Many new lines above move the later hunk far away from where it was.
        let mut lines: Vec<_> = block.repeat(12).lines().map(str::to_owned).collect();
        lines[60] = "  changed".into();
        lines.insert(1, "  long\n".repeat(30).trim_end().to_owned());
        repo.write("app/a.txt", &(lines.join("\n") + "\n"));
        commit(&root, "main", &["a.txt".to_owned()], &[part(&root, "a.txt", &[1])], "x").unwrap();
        let committed = repo.git(&["show", "HEAD:app/a.txt"]);
        assert_eq!(committed.lines().position(|line| line == "  changed"), Some(60));

        repo.write("app/a.txt", &(lines.join("\n") + "\nend"));
        repo.git(&["reset", "-q", "--soft", "HEAD~1"]);
        discard(&root, &part(&root, "a.txt", &[1])).unwrap();
        let left = repo.read("app/a.txt").unwrap();
        assert!(left.ends_with("}\nend") && !left.contains("changed") && left.matches("long").count() == 30);
        assert_eq!(left.lines().count(), 12 * 8 + 31);
    }
}
