use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use tauri::Url;

/// "clip.mp4" exists, so the next one becomes "clip (1).mp4". Nothing is ever
/// silently overwritten. The live path uses `live_target`, which also reserves
/// names that are not on disk yet.
#[cfg(test)]
pub fn unique_path(dir: &Path, file_name: &str) -> PathBuf {
    next_free(dir, file_name, |candidate| candidate.exists())
}

/// Name for `counter`: 0 keeps the plain name, 1 makes "clip (1).mp4".
fn numbered(dir: &Path, file_name: &str, counter: u32) -> PathBuf {
    if counter == 0 {
        return dir.join(file_name);
    }
    let (stem, extension) = split_name(file_name);
    let name = match extension {
        Some(extension) => format!("{stem} ({counter}).{extension}"),
        None => format!("{stem} ({counter})"),
    };
    dir.join(name)
}

/// The first name the caller does not consider taken.
pub fn next_free(dir: &Path, file_name: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    (0..10_000u32)
        .map(|counter| numbered(dir, file_name, counter))
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| numbered(dir, file_name, 10_000))
}

fn reserved() -> &'static Mutex<HashSet<PathBuf>> {
    static RESERVED: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    RESERVED.get_or_init(|| Mutex::new(HashSet::new()))
}

/// The live download path. A name is reserved in this process before the file
/// exists, so two download starts can never pick the same target, and a file
/// already on disk is still numbered around.
pub fn live_target(dir: &Path, file_name: &str) -> PathBuf {
    let mut reserved = reserved().lock().expect("download reservations");
    let target = next_free(dir, file_name, |candidate| {
        candidate.exists() || reserved.contains(candidate)
    });
    reserved.insert(target.clone());
    target
}

fn split_name(file_name: &str) -> (&str, Option<&str>) {
    match file_name.rfind('.') {
        Some(index) if index > 0 && index + 1 < file_name.len() => {
            (&file_name[..index], Some(&file_name[index + 1..]))
        }
        _ => (file_name, None),
    }
}

/// The site's own file name, decoded, with any path part stripped.
pub fn file_name_from_url(url: &Url) -> String {
    let raw = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .unwrap_or_default();
    let decoded = percent_decode(raw);
    let cleaned = clean_file_name(&decoded);
    if cleaned.is_empty() {
        "download".to_string()
    } else {
        cleaned
    }
}

/// Strips the characters Windows refuses in a file name, decodes nothing, and
/// trims leading and trailing dots so a name can never become `.` or `..`.
pub fn clean_file_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|character| {
            !matches!(
                character,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
            )
        })
        .collect();
    cleaned.trim().trim_matches('.').to_string()
}

/// The file name inside a `Content-Disposition` header, plain or RFC 5987
/// encoded. `None` when the header carries no name.
pub fn name_from_content_disposition(header: &str) -> Option<String> {
    for part in header.split(';').skip(1) {
        let part = part.trim();
        let (key, value) = part.split_once('=')?;
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim().trim_matches('"');
        let decoded = if key == "filename*" {
            match value.split_once("''") {
                Some((_, encoded)) => percent_decode(encoded),
                None => value.to_string(),
            }
        } else if key == "filename" {
            percent_decode(value)
        } else {
            continue;
        };
        let cleaned = clean_file_name(&decoded);
        if !cleaned.is_empty() {
            return Some(cleaned);
        }
    }
    None
}

/// The file name WebView2 suggests through `ResultFilePath`, when it carries a
/// real name. The default it falls back to is a bare `download`, which is the
/// same as having no suggestion.
pub fn suggested_name(result_path: &str) -> Option<String> {
    let file_name = Path::new(result_path).file_name()?.to_string_lossy();
    let cleaned = clean_file_name(&file_name);
    if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("download") {
        None
    } else {
        Some(cleaned)
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("muse-download-test-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn free_name_is_used_as_is() {
        let dir = temp_dir("free");
        assert_eq!(unique_path(&dir, "clip.mp4"), dir.join("clip.mp4"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn collisions_get_numbered_copies() {
        let dir = temp_dir("collide");
        fs::write(dir.join("clip.mp4"), b"one").expect("write file");
        assert_eq!(unique_path(&dir, "clip.mp4"), dir.join("clip (1).mp4"));

        fs::write(dir.join("clip (1).mp4"), b"two").expect("write file");
        assert_eq!(unique_path(&dir, "clip.mp4"), dir.join("clip (2).mp4"));

        fs::write(dir.join("clip (2).mp4"), b"three").expect("write file");
        assert_eq!(unique_path(&dir, "clip.mp4"), dir.join("clip (3).mp4"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn repeat_downloads_never_share_a_target() {
        let dir = temp_dir("repeat-live");
        let first = live_target(&dir, "download-test.txt");
        let second = live_target(&dir, "download-test.txt");
        let third = live_target(&dir, "download-test.txt");
        assert_ne!(first, second);
        assert_ne!(second, third);
        assert_eq!(second, dir.join("download-test (1).txt"));
        assert_eq!(third, dir.join("download-test (2).txt"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn next_free_skips_every_taken_number() {
        let dir = temp_dir("next-free");
        let taken = [dir.join("a.txt"), dir.join("a (1).txt")];
        let target = next_free(&dir, "a.txt", |candidate| {
            taken.contains(&candidate.to_path_buf())
        });
        assert_eq!(target, dir.join("a (2).txt"));
    }

    #[test]
    fn names_without_an_extension_still_get_a_number() {
        let dir = temp_dir("no-extension");
        fs::write(dir.join("recording"), b"one").expect("write file");
        assert_eq!(unique_path(&dir, "recording"), dir.join("recording (1)"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn site_file_names_are_decoded_and_cleaned() {
        let url: Url = "https://muse.ai/files/my%20holiday%20clip.mp4?token=abc"
            .parse()
            .expect("url");
        assert_eq!(file_name_from_url(&url), "my holiday clip.mp4");

        let url: Url = "https://muse.ai/".parse().expect("url");
        assert_eq!(file_name_from_url(&url), "download");

        let url: Url = "https://muse.ai/files/..%2Fwindows%5Csystem32.exe"
            .parse()
            .expect("url");
        assert!(!file_name_from_url(&url).contains('/'));
        assert!(!file_name_from_url(&url).contains('\\'));
    }

    #[test]
    fn content_disposition_names_are_parsed() {
        assert_eq!(
            name_from_content_disposition("attachment; filename=\"clip (3).mp4\""),
            Some("clip (3).mp4".to_string())
        );
        assert_eq!(
            name_from_content_disposition("attachment; filename*=UTF-8''%D9%82%D9%84%D9%85.mp4"),
            Some("قلم.mp4".to_string())
        );
        assert_eq!(
            name_from_content_disposition("attachment; filename=\"../../evil.exe\""),
            Some("evil.exe".to_string())
        );
        assert_eq!(name_from_content_disposition("attachment"), None);
        assert_eq!(name_from_content_disposition(""), None);
    }

    #[test]
    fn suggested_names_are_taken_from_the_path_tail() {
        assert_eq!(
            suggested_name(r"C:\Users\samer\Downloads\holiday clip.mp4"),
            Some("holiday clip.mp4".to_string())
        );
        assert_eq!(suggested_name(""), None);
        assert_eq!(suggested_name(r"C:\Users\samer\Downloads\download"), None);
        assert_eq!(suggested_name(r"C:\Users\samer\Downloads\DOWNLOAD"), None);
        assert_eq!(
            suggested_name("traversal/..\\evil:name.exe"),
            Some("evilname.exe".to_string())
        );
    }
}
