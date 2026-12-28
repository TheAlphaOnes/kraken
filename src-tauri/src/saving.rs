//! Writes a file of the app's own settings whole or not at all, so that a crash or a full
//! disk cannot leave half of it.

use std::{
    fs,
    io::{self, Write},
    path::Path,
    process,
    sync::atomic::{AtomicU32, Ordering},
};

pub fn write(path: &Path, text: &str) -> io::Result<()> {
    static SAVES: AtomicU32 = AtomicU32::new(0);
    // A link that the user made stays one.
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // Each save has a draft of its own, so that two at once cannot mix.
    let draft = path.with_file_name(format!(".{name}.{}-{}.tmp", process::id(), SAVES.fetch_add(1, Ordering::Relaxed)));
    let written = replace(&path, &draft, text);
    if written.is_err() {
        // The error of the save is the one to tell.
        let _ = fs::remove_file(&draft);
    }
    written
}

fn replace(path: &Path, draft: &Path, text: &str) -> io::Result<()> {
    let mut file = fs::File::create(draft)?;
    if let Ok(old) = fs::metadata(path) {
        file.set_permissions(old.permissions())?;
    }
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    fs::rename(draft, path)
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    #[test]
    fn saves_at_once_leave_one_of_them_whole() {
        let folder = std::env::temp_dir().join(format!("kraken-saving-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.json");
        thread::scope(|scope| {
            for letter in ["a", "b", "c", "d"] {
                let file = &file;
                scope.spawn(move || write(file, &letter.repeat(100_000)).unwrap());
            }
        });
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.len() == 100_000 && text.bytes().all(|byte| byte == text.as_bytes()[0]));
        #[cfg(unix)]
        {
            let link = folder.join("link.json");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            write(&link, "new").unwrap();
            assert!(link.is_symlink());
            assert_eq!(fs::read_to_string(&file).unwrap(), "new");
            fs::remove_file(link).unwrap();
        }
        // No draft stays.
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }
}
