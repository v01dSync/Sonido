use std::path::Path;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use walkdir::WalkDir;

use crate::models::TrackInfo;

const SUPPORTED_EXTENSIONS: &[&str] = &["mp3", "flac", "wav", "ogg", "m4a", "aac", "opus"];

/// Parses ReplayGain dB string such as `"-6.42 dB"` or `"+1.5dB"` into `f32`.
pub fn parse_replaygain_db(raw: &str) -> Option<f32> {
    let cleaned = raw
        .trim()
        .trim_end_matches(|c: char| c.is_ascii_alphabetic() || c.is_whitespace());
    let val: f32 = cleaned.trim().parse().ok()?;
    if val.is_finite() && (-40.0..=30.0).contains(&val) {
        Some(val)
    } else {
        None
    }
}

/// Reads ReplayGain / R128 loudness metadata from a local audio file and converts it
/// to dB relative to YouTube's `-14 LUFS` reference (`+dB` = louder than `-14 LUFS`).
pub fn read_track_loudness_db(path: &Path) -> Option<f32> {
    let tagged_file = Probe::open(path).ok()?.read().ok()?;
    let tag = tagged_file
        .primary_tag()
        .or_else(|| tagged_file.first_tag())?;

    if let Some(raw) = tag
        .get_string(&ItemKey::ReplayGainTrackGain)
        .or_else(|| tag.get_string(&ItemKey::ReplayGainAlbumGain))
    {
        if let Some(gain_db) = parse_replaygain_db(raw) {
            // ReplayGain targets -18 LUFS; relative to -14 LUFS: louder = -gain_db - 4.0
            return Some((-gain_db - 4.0).clamp(-40.0, 20.0));
        }
    }

    for item in tag.items() {
        let key_upper = format!("{:?}", item.key()).to_ascii_uppercase();
        if let Some(val_str) = item.value().text() {
            if key_upper.contains("R128_TRACK_GAIN") || key_upper.contains("R128_ALBUM_GAIN") {
                if let Ok(q78) = val_str.trim().parse::<i32>() {
                    let gain_db = q78 as f32 / 256.0;
                    // R128 targets -23 LUFS; relative to -14 LUFS: louder = -gain_db - 9.0
                    return Some((-gain_db - 9.0).clamp(-40.0, 20.0));
                }
            } else if key_upper.contains("REPLAYGAIN_TRACK_GAIN")
                || key_upper.contains("REPLAYGAIN_ALBUM_GAIN")
            {
                if let Some(gain_db) = parse_replaygain_db(val_str) {
                    return Some((-gain_db - 4.0).clamp(-40.0, 20.0));
                }
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_replaygain_db_strings() {
        assert_eq!(parse_replaygain_db("-6.42 dB"), Some(-6.42));
        assert_eq!(parse_replaygain_db("+2.5dB"), Some(2.5));
        assert_eq!(parse_replaygain_db("invalid"), None);
    }
}

pub fn is_supported_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| SUPPORTED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn read_track_metadata(path: &Path) -> Result<TrackInfo, String> {
    if !path.exists() {
        return Err(format!("File does not exist: {}", path.display()));
    }

    let path_str = path.to_string_lossy().to_string();
    let fallback_title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown Track")
        .to_string();

    let mut title = fallback_title;
    let mut artist = String::from("Unknown Artist");
    let mut album = String::from("Local Library");
    let mut duration_ms = 0_u64;
    let mut cover_data_url = None;

    if let Ok(tagged_file) = Probe::open(path).and_then(|p| p.read()) {
        duration_ms = tagged_file.properties().duration().as_millis() as u64;

        if let Some(tag) = tagged_file
            .primary_tag()
            .or_else(|| tagged_file.first_tag())
        {
            if let Some(t) = tag.title().filter(|s| !s.trim().is_empty()) {
                title = t.to_string();
            }
            if let Some(a) = tag.artist().filter(|s| !s.trim().is_empty()) {
                artist = a.to_string();
            }
            if let Some(al) = tag.album().filter(|s| !s.trim().is_empty()) {
                album = al.to_string();
            }
            if let Some(pic) = tag.pictures().first() {
                let mime = pic
                    .mime_type()
                    .map(|m| m.as_str())
                    .unwrap_or("image/jpeg");
                let encoded = BASE64.encode(pic.data());
                cover_data_url = Some(format!("data:{mime};base64,{encoded}"));
            }
        }
    }

    Ok(TrackInfo {
        id: path_str.clone(),
        path: path_str,
        title,
        artist,
        album,
        duration_ms,
        cover_data_url,
        cover_url: None,
        source: String::from("local"),
        source_id: None,
        is_demo: false,
        cached: true,
    })
}

pub fn scan_audio_folder(dir: &Path) -> Vec<TrackInfo> {
    let mut tracks = Vec::new();
    for entry in WalkDir::new(dir)
        .follow_links(true)
        .into_iter()
        .filter_map(Result::ok)
    {
        let path = entry.path();
        if path.is_file() && is_supported_audio(path) {
            if let Ok(track) = read_track_metadata(path) {
                tracks.push(track);
            }
        }
    }
    tracks.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    tracks
}

#[cfg(test)]
pub fn demo_track_info() -> TrackInfo {
    TrackInfo {
        id: String::from("__sonido_demo_synth__"),
        path: String::from("__sonido_demo_synth__"),
        title: String::from("Sonido Synth Pulse (Demo)"),
        artist: String::from("Built-in Rust Synthesizer"),
        album: String::from("Phase 1 Verification"),
        duration_ms: 120_000,
        cover_data_url: None,
        cover_url: None,
        source: String::from("demo"),
        source_id: None,
        is_demo: true,
        cached: true,
    }
}
