use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::models::TrackInfo;

const YTM_SEARCH_URL: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const YTM_BROWSE_URL: &str = "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false";
const YTM_ARTIST_FILTER_PARAMS: &str = "EgWKAQIgAWoKEAkQBRAKEAMQBA%3D%3D";
const DEEZER_ARTIST_SEARCH_URL: &str = "https://api.deezer.com/search/artist";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistArtEvent {
    pub artist: String,
    pub track_id: String,
    pub url: Option<String>,
}

pub fn primary_artist_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    let mut cut = trimmed.len();
    for sep in [" feat.", " feat ", " ft.", " ft ", " featuring ", " x ", " × ", ",", "&", ";", "/"] {
        if let Some(idx) = lower.find(sep) {
            if idx > 0 && idx < cut {
                cut = idx;
            }
        }
    }
    let clean = trimmed[..cut].trim().trim_matches('"').trim();
    if clean.eq_ignore_ascii_case("unknown artist") || clean.eq_ignore_ascii_case("youtube music") {
        String::new()
    } else {
        clean.to_string()
    }
}

pub fn upgrade_artist_banner_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains("googleusercontent.com") || trimmed.contains("ggpht.com") {
        if let Some(eq_idx) = trimmed.rfind('=') {
            let prefix = &trimmed[..eq_idx];
            if prefix.starts_with("http") {
                return format!("{prefix}=w1600-h900-l90-rj");
            }
        }
    }
    trimmed.to_string()
}

fn parse_ytm_artist_browse_id(root: &Value, target_artist: &str) -> Option<String> {
    let target_l = target_artist.trim().to_ascii_lowercase();
    let sections = root.pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")?.as_array()?;
    let mut first_valid: Option<String> = None;

    for sec in sections {
        let Some(items) = sec.pointer("/musicShelfRenderer/contents").and_then(|v| v.as_array()) else {
            continue;
        };
        for item in items {
            let Some(row) = item.get("musicResponsiveListItemRenderer") else {
                continue;
            };
            let Some(browse_id) = row
                .pointer("/navigationEndpoint/browseEndpoint/browseId")
                .and_then(|v| v.as_str())
                .filter(|id| id.starts_with("UC"))
            else {
                continue;
            };
            let name = row
                .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if name == target_l {
                return Some(browse_id.to_string());
            }
            if first_valid.is_none() {
                first_valid = Some(browse_id.to_string());
            }
        }
    }
    first_valid
}

fn parse_ytm_artist_banner(root: &Value) -> Option<String> {
    let thumbs = root
        .pointer("/header/musicImmersiveHeaderRenderer/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .or_else(|| {
            root.pointer("/header/musicVisualHeaderRenderer/foregroundThumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        })
        .or_else(|| {
            root.pointer("/header/musicVisualHeaderRenderer/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        })?
        .as_array()?;

    let best = thumbs
        .iter()
        .filter_map(|t| {
            let url = t.get("url")?.as_str()?;
            let w = t.get("width").and_then(|v| v.as_u64()).unwrap_or(0);
            Some((w, url))
        })
        .max_by_key(|(w, _)| *w)
        .map(|(_, u)| upgrade_artist_banner_url(u))?;

    if best.is_empty() {
        None
    } else {
        Some(best)
    }
}

pub fn parse_deezer_artist_picture(root: &Value, target_artist: &str) -> Option<String> {
    let target_l = target_artist.trim().to_ascii_lowercase();
    let arr = root.get("data")?.as_array()?;
    let mut fallback: Option<String> = None;

    for item in arr {
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let pic = item
            .get("picture_xl")
            .or_else(|| item.get("picture_big"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|u| !u.is_empty() && !u.contains("/artist//"));
        let Some(url) = pic else {
            continue;
        };
        if name == target_l {
            return Some(url.to_string());
        }
        if fallback.is_none() {
            fallback = Some(url.to_string());
        }
    }
    fallback
}

fn web_remix_context() -> Value {
    json!({
        "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": "1.20250101.01.00",
            "hl": "en",
            "gl": "US"
        }
    })
}

async fn fetch_ytm_artist_banner(client: &reqwest::Client, artist: &str) -> Option<String> {
    let search_body = json!({
        "context": web_remix_context(),
        "query": artist,
        "params": YTM_ARTIST_FILTER_PARAMS
    });
    let search_resp = client
        .post(YTM_SEARCH_URL)
        .timeout(Duration::from_secs(6))
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .json(&search_body)
        .send()
        .await
        .ok()?;
    if !search_resp.status().is_success() {
        return None;
    }
    let search_json = search_resp.json::<Value>().await.ok()?;
    let browse_id = parse_ytm_artist_browse_id(&search_json, artist)?;

    let browse_body = json!({
        "context": web_remix_context(),
        "browseId": browse_id
    });
    let browse_resp = client
        .post(YTM_BROWSE_URL)
        .timeout(Duration::from_secs(6))
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .json(&browse_body)
        .send()
        .await
        .ok()?;
    if !browse_resp.status().is_success() {
        return None;
    }
    let browse_json = browse_resp.json::<Value>().await.ok()?;
    parse_ytm_artist_banner(&browse_json)
}

async fn fetch_deezer_artist_art(client: &reqwest::Client, artist: &str) -> Option<String> {
    let resp = client
        .get(DEEZER_ARTIST_SEARCH_URL)
        .timeout(Duration::from_secs(6))
        .query(&[("q", artist), ("limit", "3")])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json = resp.json::<Value>().await.ok()?;
    parse_deezer_artist_picture(&json, artist)
}

pub struct ArtistArtCache {
    index_path: PathBuf,
    entries: Mutex<HashMap<String, String>>,
    misses: Mutex<HashMap<String, ()>>,
}

impl ArtistArtCache {
    pub fn new(cache_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&cache_dir);
        let index_path = cache_dir.join("index.json");
        let entries = fs::read(&index_path)
            .ok()
            .and_then(|b| serde_json::from_slice::<HashMap<String, String>>(&b).ok())
            .unwrap_or_default();
        Self {
            index_path,
            entries: Mutex::new(entries),
            misses: Mutex::new(HashMap::new()),
        }
    }

    fn save(&self, map: &HashMap<String, String>) {
        if let Ok(json) = serde_json::to_vec_pretty(map) {
            let tmp = self.index_path.with_extension("tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &self.index_path);
            }
        }
    }

    pub fn get_cached(&self, artist_raw: &str) -> Option<String> {
        let key = primary_artist_name(artist_raw).to_ascii_lowercase();
        if key.is_empty() {
            return None;
        }
        self.entries.lock().ok()?.get(&key).cloned()
    }

    pub async fn resolve_for_track(
        &self,
        client: &reqwest::Client,
        track: &TrackInfo,
    ) -> Option<String> {
        let artist = primary_artist_name(&track.artist);
        if artist.is_empty() {
            return None;
        }
        let key = artist.to_ascii_lowercase();

        if let Ok(guard) = self.entries.lock() {
            if let Some(hit) = guard.get(&key) {
                return Some(hit.clone());
            }
        }
        if let Ok(guard) = self.misses.lock() {
            if guard.contains_key(&key) {
                return None;
            }
        }

        // Prefer widescreen YouTube Music artist banners, then Deezer portrait fallback
        let resolved = match fetch_ytm_artist_banner(client, &artist).await {
            Some(u) => Some(u),
            None => fetch_deezer_artist_art(client, &artist).await,
        };

        if let Some(ref url) = resolved {
            if let Ok(mut guard) = self.entries.lock() {
                guard.insert(key, url.clone());
                self.save(&guard);
            }
        } else if let Ok(mut guard) = self.misses.lock() {
            guard.insert(key, ());
        }
        resolved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_primary_artist_name() {
        assert_eq!(primary_artist_name("The Weeknd, Daft Punk"), "The Weeknd");
        assert_eq!(primary_artist_name("Witt Lowry feat. Ava Max"), "Witt Lowry");
        assert_eq!(primary_artist_name("TAK & Hatsune Miku"), "TAK");
        assert_eq!(primary_artist_name("Unknown Artist"), "");
    }

    #[test]
    fn upgrades_artist_banner_url_resolution() {
        assert_eq!(
            upgrade_artist_banner_url("https://lh3.googleusercontent.com/abc123=w544-h544-p-l90-rj"),
            "https://lh3.googleusercontent.com/abc123=w1600-h900-l90-rj"
        );
    }

    #[test]
    fn extracts_deezer_picture_xl_from_json() {
        let sample = json!({
            "data": [
                { "name": "Other", "picture_xl": "https://cdn.example/other.jpg" },
                { "name": "The Weeknd", "picture_xl": "https://cdn.example/weeknd-1000.jpg" }
            ]
        });
        assert_eq!(
            parse_deezer_artist_picture(&sample, "The Weeknd"),
            Some(String::from("https://cdn.example/weeknd-1000.jpg"))
        );
    }
}
