use std::path::{Path, PathBuf};

use tauri::webview::DownloadEvent;
use tauri::{AppHandle, Url};

use crate::notify;

/// "clip.mp4" exists, so the next one becomes "clip (1).mp4". Nothing is ever
/// silently overwritten.
pub fn unique_path(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let (stem, extension) = split_name(file_name);
    for counter in 1..10_000 {
        let name = match extension {
            Some(extension) => format!("{stem} ({counter}).{extension}"),
            None => format!("{stem} ({counter})"),
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem} ({})", 10_000))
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
    let cleaned: String = decoded
        .chars()
        .filter(|character| {
            !matches!(
                character,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
            )
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    if trimmed.is_empty() {
        "download".to_string()
    } else {
        trimmed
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

pub fn on_download(app: &AppHandle, dir: &Path, event: DownloadEvent<'_>) -> bool {
    match event {
        DownloadEvent::Requested { url, destination } => {
            let target = unique_path(dir, &file_name_from_url(&url));
            log::info!("download requested, saving to {}", target.display());
            *destination = target;
            true
        }
        DownloadEvent::Finished { path, success, .. } => {
            match (&path, success) {
                (Some(path), true) => {
                    log::info!("download finished: {}", path.display());
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| "the file".to_string());
                    notify::toast(
                        app,
                        "Download complete",
                        &format!("{name} is in your Downloads folder."),
                    );
                }
                (_, true) => {
                    log::info!("download finished but the path is unknown");
                    notify::toast(
                        app,
                        "Download complete",
                        "The file is in your Downloads folder.",
                    );
                }
                (_, false) => {
                    log::warn!("download failed");
                    notify::toast(app, "Download failed", "The file was not saved.");
                }
            }
            true
        }
        _ => true,
    }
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
}
