//! Pictures, sounds and films of a project, sent in parts, so that a long film
//! starts at once and can be searched.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use serde::Serialize;
use tauri::{
    AppHandle, Manager, State, Url,
    http::{Request, Response, StatusCode, header},
};

use super::{Projects, files, with_root};

/// The page names a file as `<scheme>://localhost/?project=…&path=…`.
pub const SCHEME: &str = "kraken-media";
/// Of a film. The player asks for the next part when it needs it.
const LARGEST_PART: u64 = 4 << 20;
/// A picture comes in one piece.
const LARGEST_WHOLE: u64 = 100 << 20;

#[derive(Debug, Serialize)]
pub struct Media {
    /// Changes when the file does.
    version: String,
    size: u64,
}

/// Only these, so that nothing else of a project can be read this way. `media-kind.ts` has the same endings.
fn type_of(file: &str) -> Option<&'static str> {
    Some(match file.rsplit('.').next()?.to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        "heic" => "image/heic",
        "tif" | "tiff" => "image/tiff",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "aif" | "aiff" => "audio/aiff",
        _ => return None,
    })
}

fn look(root: &Path, file: &str) -> Result<Media, String> {
    type_of(file).ok_or_else(|| format!("“{file}” is not a picture, a sound or a film."))?;
    let path = files::existing(root, file)?;
    let details = path.metadata().map_err(|error| format!("Could not open “{file}”: {error}"))?;
    if !details.is_file() {
        return Err(format!("“{file}” is not a file."));
    }
    Ok(Media { version: files::version(&details), size: details.len() })
}

#[tauri::command]
pub async fn project_media(projects: State<'_, Projects>, project: String, path: String) -> Result<Media, String> {
    with_root(projects, project, move |root| look(root, &path)).await
}

/// Answers a player or an image element. Reads the disk, so call it away from the main thread.
pub fn respond(app: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let refuse = |status: StatusCode, why: String| {
        let mut response = Response::new(why.into_bytes());
        *response.status_mut() = status;
        response
    };
    let Ok(address) = Url::parse(&request.uri().to_string()) else {
        return refuse(StatusCode::BAD_REQUEST, "This is no address.".to_owned());
    };
    let value = |name: &str| address.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned());
    let (project, file) = (value("project").unwrap_or_default(), value("path").unwrap_or_default());
    let range = request.headers().get(header::RANGE).and_then(|range| range.to_str().ok());
    let answer = app.state::<Projects>().root(&project).and_then(|root| part(&root, &file, range));
    answer.unwrap_or_else(|why| refuse(StatusCode::NOT_FOUND, why))
}

fn part(root: &Path, file: &str, range: Option<&str>) -> Result<Response<Vec<u8>>, String> {
    let Media { size, .. } = look(root, file)?;
    let failed = |error: std::io::Error| format!("Could not read “{file}”: {error}");
    let wrong = |error: tauri::http::Error| error.to_string();
    let answer = Response::builder()
        .header(header::CONTENT_TYPE, type_of(file).unwrap_or_default())
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::ACCEPT_RANGES, "bytes");
    let (start, end) = match range {
        None if size > LARGEST_WHOLE => return Err(format!("“{file}” is too large to show here.")),
        None => (0, size),
        Some(range) => match span(range, size) {
            Some(span) => span,
            None => {
                let answer = answer.status(StatusCode::RANGE_NOT_SATISFIABLE);
                return answer.header(header::CONTENT_RANGE, format!("bytes */{size}")).body(Vec::new()).map_err(wrong);
            }
        },
    };
    let mut open = File::open(files::existing(root, file)?).map_err(failed)?;
    open.seek(SeekFrom::Start(start)).map_err(failed)?;
    let mut bytes = Vec::new();
    open.take(end - start).read_to_end(&mut bytes).map_err(failed)?;
    let answer = match range {
        None => answer,
        Some(_) => {
            let last = start + (bytes.len() as u64).max(1) - 1;
            answer.status(StatusCode::PARTIAL_CONTENT).header(header::CONTENT_RANGE, format!("bytes {start}-{last}/{size}"))
        }
    };
    answer.body(bytes).map_err(wrong)
}

/// The first byte and the one after the last, of a header such as `bytes=100-`. Never more than a part.
fn span(range: &str, size: u64) -> Option<(u64, u64)> {
    let (from, to) = range.strip_prefix("bytes=")?.split(',').next()?.trim().split_once('-')?;
    let (start, end) = match (from.parse::<u64>().ok(), to.parse::<u64>().ok()) {
        (Some(start), Some(last)) => (start, last.saturating_add(1)),
        (Some(start), None) if to.is_empty() => (start, size),
        (None, Some(count)) if from.is_empty() => (size.saturating_sub(count), size),
        _ => return None,
    };
    let end = end.min(size).min(start.saturating_add(LARGEST_PART));
    (start < end).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_part_is_never_outside_of_the_file() {
        assert_eq!(span("bytes=0-1", 100), Some((0, 2)));
        assert_eq!(span("bytes=90-", 100), Some((90, 100)));
        assert_eq!(span("bytes=-10", 100), Some((90, 100)));
        assert_eq!(span("bytes=50-500", 100), Some((50, 100)));
        assert_eq!(span("bytes=0-", u64::MAX), Some((0, LARGEST_PART)));
        for wrong in ["bytes=100-", "bytes=9-3", "bytes=x-", "bytes=-", "0-1", "bytes=-0"] {
            assert_eq!(span(wrong, 100), None, "{wrong}");
        }
    }

    #[test]
    fn sends_only_media_of_the_project() {
        let root = std::env::temp_dir().join(format!("kraken-media-{}", std::process::id()));
        fs::create_dir_all(root.join("in")).unwrap();
        let project = root.join("in").canonicalize().unwrap();
        fs::write(project.join("a.MP4"), b"0123456789").unwrap();
        fs::write(project.join("key.txt"), b"secret").unwrap();
        fs::write(root.join("out.png"), b"outside").unwrap();

        let some = part(&project, "a.MP4", Some("bytes=2-4")).unwrap();
        assert_eq!((some.status(), some.body().as_slice()), (StatusCode::PARTIAL_CONTENT, &b"234"[..]));
        assert_eq!(some.headers()[header::CONTENT_RANGE], "bytes 2-4/10");
        assert_eq!(some.headers()[header::CONTENT_TYPE], "video/mp4");
        let all = part(&project, "a.MP4", None).unwrap();
        assert_eq!((all.status(), all.body().len()), (StatusCode::OK, 10));
        assert_eq!(part(&project, "a.MP4", Some("bytes=10-")).unwrap().status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert!(part(&project, "key.txt", None).is_err());
        assert!(part(&project, "../out.png", None).is_err());
        fs::remove_dir_all(&root).unwrap();
    }
}
