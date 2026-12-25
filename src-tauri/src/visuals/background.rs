use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::http::{header, Response, StatusCode};

const MAX_VIDEO_RANGE_CHUNK: u64 = 4 * 1024 * 1024; // 4 MiB streaming slice for instant .mp4 startup & low RAM

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomBackgroundInfo {
    pub url: String,
    pub media_type: String, // "image" | "video"
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredBackgroundMeta {
    file_name: String,
    ext: String,
    media_type: String,
    version_ts: u64,
}

fn bg_meta_path(bg_dir: &Path) -> PathBuf {
    bg_dir.join("meta.json")
}

fn bg_file_path(bg_dir: &Path, ext: &str) -> PathBuf {
    bg_dir.join(format!("wallpaper.{ext}"))
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn bg_asset_url(version_ts: u64) -> String {
    #[cfg(target_os = "windows")]
    {
        format!("http://sonidobg.localhost/wallpaper?v={version_ts}")
    }
    #[cfg(not(target_os = "windows"))]
    {
        format!("sonidobg://localhost/wallpaper?v={version_ts}")
    }
}

pub fn classify_bg_extension(ext_lower: &str) -> Option<(&'static str, &'static str)> {
    match ext_lower {
        "png" => Some(("image", "image/png")),
        "jpg" | "jpeg" => Some(("image", "image/jpeg")),
        "webp" => Some(("image", "image/webp")),
        "gif" => Some(("image", "image/gif")),
        "bmp" => Some(("image", "image/bmp")),
        "avif" => Some(("image", "image/avif")),
        "mp4" | "m4v" => Some(("video", "video/mp4")),
        "webm" => Some(("video", "video/webm")),
        "mov" => Some(("video", "video/quicktime")),
        _ => None,
    }
}

fn remove_old_wallpapers(bg_dir: &Path) {
    let Ok(entries) = fs::read_dir(bg_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with("wallpaper.") || name == "meta.json" {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn load_custom_background(bg_dir: &Path) -> Option<CustomBackgroundInfo> {
    let raw = fs::read_to_string(bg_meta_path(bg_dir)).ok()?;
    let meta: StoredBackgroundMeta = serde_json::from_str(&raw).ok()?;
    let file_path = bg_file_path(bg_dir, &meta.ext);
    if !file_path.is_file() {
        return None;
    }
    Some(CustomBackgroundInfo {
        url: bg_asset_url(meta.version_ts),
        media_type: meta.media_type,
        file_name: meta.file_name,
    })
}

pub fn save_custom_background(bg_dir: &Path, source_path: &Path) -> Result<CustomBackgroundInfo, String> {
    if !source_path.is_file() {
        return Err(String::from("Selected background file does not exist."));
    }
    let ext = source_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .ok_or_else(|| String::from("Selected file has no extension."))?;

    let (media_type, _) = classify_bg_extension(&ext).ok_or_else(|| {
        String::from("Unsupported format. Use PNG, JPG, WebP, GIF, AVIF, BMP, MP4, or WebM.")
    })?;

    let file_name = source_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("wallpaper")
        .to_string();

    fs::create_dir_all(bg_dir)
        .map_err(|e| format!("Failed creating backgrounds folder: {e}"))?;
    remove_old_wallpapers(bg_dir);

    let dest = bg_file_path(bg_dir, &ext);
    // Bit-for-bit copy: preserves 100% original image quality, GIF frames, and MP4 streams.
    fs::copy(source_path, &dest).map_err(|e| format!("Failed copying background file: {e}"))?;

    let version_ts = now_millis();
    let meta = StoredBackgroundMeta {
        file_name: file_name.clone(),
        ext,
        media_type: media_type.to_string(),
        version_ts,
    };
    let json = serde_json::to_string_pretty(&meta)
        .map_err(|e| format!("Failed serializing background metadata: {e}"))?;
    fs::write(bg_meta_path(bg_dir), json)
        .map_err(|e| format!("Failed saving background metadata: {e}"))?;

    Ok(CustomBackgroundInfo {
        url: bg_asset_url(version_ts),
        media_type: media_type.to_string(),
        file_name,
    })
}

pub fn clear_custom_background(bg_dir: &Path) {
    remove_old_wallpapers(bg_dir);
}

fn parse_byte_range(header_val: &str, total_len: u64) -> Option<(u64, u64)> {
    if total_len == 0 {
        return None;
    }
    let trimmed = header_val.trim();
    let spec = trimmed.strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (start_s, end_s) = first.split_once('-')?;
    if start_s.is_empty() {
        let suffix: u64 = end_s.parse().ok()?;
        let start = total_len.saturating_sub(suffix);
        return Some((start, total_len - 1));
    }
    let start: u64 = start_s.parse().ok()?;
    if start >= total_len {
        return None;
    }
    let end = if end_s.is_empty() {
        start
            .saturating_add(MAX_VIDEO_RANGE_CHUNK - 1)
            .min(total_len - 1)
    } else {
        end_s.parse::<u64>().ok()?.min(total_len - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

fn empty_response(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .body(Vec::new())
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

pub fn build_background_response(bg_dir: &Path, range_header: Option<&str>) -> Response<Vec<u8>> {
    let Ok(raw) = fs::read_to_string(bg_meta_path(bg_dir)) else {
        return empty_response(StatusCode::NOT_FOUND);
    };
    let Ok(meta) = serde_json::from_str::<StoredBackgroundMeta>(&raw) else {
        return empty_response(StatusCode::NOT_FOUND);
    };
    let Some((_, mime)) = classify_bg_extension(&meta.ext) else {
        return empty_response(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    };
    let file_path = bg_file_path(bg_dir, &meta.ext);
    let Ok(mut file) = File::open(&file_path) else {
        return empty_response(StatusCode::NOT_FOUND);
    };
    let Ok(file_meta) = file.metadata() else {
        return empty_response(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let total_len = file_meta.len();

    if let Some(range_str) = range_header {
        if let Some((start, end)) = parse_byte_range(range_str, total_len) {
            let chunk_len = (end - start + 1) as usize;
            let mut buf = vec![0u8; chunk_len];
            if file.seek(SeekFrom::Start(start)).is_ok() && file.read_exact(&mut buf).is_ok() {
                return Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::CONTENT_LENGTH, chunk_len.to_string())
                    .header(
                        header::CONTENT_RANGE,
                        format!("bytes {start}-{end}/{total_len}"),
                    )
                    .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .body(buf)
                    .unwrap_or_else(|_| empty_response(StatusCode::INTERNAL_SERVER_ERROR));
            }
        }
        return Response::builder()
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{total_len}"))
            .body(Vec::new())
            .unwrap_or_else(|_| empty_response(StatusCode::RANGE_NOT_SATISFIABLE));
    }

    let mut data = Vec::with_capacity(total_len as usize);
    if file.read_to_end(&mut data).is_err() {
        return empty_response(StatusCode::INTERNAL_SERVER_ERROR);
    }
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, data.len().to_string())
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(data)
        .unwrap_or_else(|_| empty_response(StatusCode::INTERNAL_SERVER_ERROR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_image_gif_and_video_extensions() {
        assert_eq!(classify_bg_extension("png"), Some(("image", "image/png")));
        assert_eq!(classify_bg_extension("gif"), Some(("image", "image/gif")));
        assert_eq!(classify_bg_extension("mp4"), Some(("video", "video/mp4")));
        assert_eq!(classify_bg_extension("webm"), Some(("video", "video/webm")));
        assert_eq!(classify_bg_extension("exe"), None);
    }

    #[test]
    fn parses_http_byte_ranges_with_chunk_cap() {
        assert_eq!(parse_byte_range("bytes=0-1023", 10_000), Some((0, 1023)));
        assert_eq!(parse_byte_range("bytes=500-", 1000), Some((500, 999)));
        assert_eq!(
            parse_byte_range("bytes=0-", 50 * 1024 * 1024),
            Some((0, MAX_VIDEO_RANGE_CHUNK - 1))
        );
        assert_eq!(parse_byte_range("bytes=1000-", 1000), None);
    }
}
