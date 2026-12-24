use serde::Deserialize;
use serde_json::{json, Value};

use crate::models::TrackInfo;

const YTM_SEARCH_URL: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const YTM_SONGS_PARAMS: &str = "EgWKAQIIAWoKEAMQBBAJEAoQBQ%3D%3D";

pub async fn search_music(client: &reqwest::Client, query: &str) -> Result<Vec<TrackInfo>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    // Primary: YouTube Music InnerTube (returns official songs with videoId)
    if let Ok(ytm_results) = search_ytm_innertube(client, trimmed).await {
        if !ytm_results.is_empty() {
            return Ok(ytm_results);
        }
    }

    // Fallback: iTunes public metadata search (will auto-match via smart puller on play)
    search_itunes(client, trimmed).await
}

pub async fn search_ytm_innertube(
    client: &reqwest::Client,
    query: &str,
) -> Result<Vec<TrackInfo>, String> {
    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20241127.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": query,
        "params": YTM_SONGS_PARAMS
    });

    let resp = client
        .post(YTM_SEARCH_URL)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("YTM search request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("YTM search HTTP {}", resp.status()));
    }

    let root: Value = resp
        .json()
        .await
        .map_err(|e| format!("YTM search JSON parse failed: {e}"))?;

    Ok(parse_ytm_search_json(&root))
}

pub fn parse_ytm_search_json(root: &Value) -> Vec<TrackInfo> {
    let mut results = Vec::new();
    collect_renderers(root, &mut results);
    results
}

fn collect_renderers(node: &Value, out: &mut Vec<TrackInfo>) {
    match node {
        Value::Object(map) => {
            if let Some(renderer) = map.get("musicResponsiveListItemRenderer") {
                if let Some(track) = parse_ytm_song_renderer(renderer) {
                    if !out.iter().any(|t| t.id == track.id) {
                        out.push(track);
                    }
                }
            }
            for val in map.values() {
                collect_renderers(val, out);
            }
        }
        Value::Array(arr) => {
            for val in arr {
                collect_renderers(val, out);
            }
        }
        _ => {}
    }
}

fn parse_ytm_song_renderer(renderer: &Value) -> Option<TrackInfo> {
    let video_id = renderer
        .pointer("/playlistItemData/videoId")
        .or_else(|| renderer.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
        .and_then(|v| v.as_str())?
        .to_string();

    let flex = renderer.get("flexColumns")?.as_array()?;

    let title = extract_runs_text(flex.first()?).filter(|s| !s.is_empty())?;

    let mut artist = String::from("Unknown Artist");
    let mut album = String::from("YouTube Music");
    let mut duration_ms = 0_u64;

    if let Some(second_col) = flex.get(1) {
        if let Some(runs) = second_col
            .pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
            .and_then(|v| v.as_array())
        {
            let parts: Vec<&str> = runs
                .iter()
                .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != "•" && *s != "·" && *s != ",")
                .collect();

            // Skip leading "Song" badge if present
            let cleaned: Vec<&str> = parts
                .into_iter()
                .filter(|s| !matches!(*s, "Song" | "Video" | "Single" | "EP"))
                .collect();

            if let Some(first) = cleaned.first() {
                artist = (*first).to_string();
            }
            for item in &cleaned {
                if let Some(ms) = parse_duration_str(item) {
                    duration_ms = ms;
                }
            }
            // Usually: [Artist, Album, Duration]
            if cleaned.len() >= 3 && parse_duration_str(cleaned[1]).is_none() {
                album = cleaned[1].to_string();
            }
        }
    }

    let cover_url = renderer
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())
        .map(upgrade_artwork_url);

    Some(TrackInfo {
        id: format!("yt:{video_id}"),
        path: format!("https://music.youtube.com/watch?v={video_id}"),
        title,
        artist,
        album,
        duration_ms,
        cover_data_url: None,
        cover_url,
        source: String::from("youtube"),
        source_id: Some(video_id),
        is_demo: false,
        cached: false,
    })
}

fn extract_runs_text(col: &Value) -> Option<String> {
    let runs = col
        .pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
        .and_then(|v| v.as_array())?;
    let joined: String = runs
        .iter()
        .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
        .collect();
    Some(joined.trim().to_string())
}

/// Upgrades Google Music (`=w`/`=s`), Apple/iTunes (`100x100bb`/`600x600bb`), and Spotify CDN
/// artwork URLs to crisp high-resolution square assets (up to 1200x1200).
pub fn upgrade_artwork_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.starts_with("data:") || trimmed.starts_with("blob:") {
        return url.to_string();
    }

    if trimmed.contains("googleusercontent.com") || trimmed.contains("ggpht.com") {
        if let Some(idx) = trimmed.find("=w").or_else(|| trimmed.find("=s")) {
            return format!("{}=w1200-h1200-l95-rj", &trimmed[..idx]);
        }
    } else if let Some(idx) = trimmed.find("=w") {
        return format!("{}=w1200-h1200-l95-rj", &trimmed[..idx]);
    }

    if trimmed.contains("mzstatic.com") {
        for size in ["100x100bb", "200x200bb", "300x300bb", "600x600bb"] {
            if trimmed.contains(size) {
                return trimmed.replace(size, "1200x1200bb");
            }
        }
    }

    if trimmed.contains("scdn.co/image/") {
        return trimmed
            .replace("ab67616d00004851", "ab67616d0000b273")
            .replace("ab67616d00001e02", "ab67616d0000b273");
    }

    trimmed.to_string()
}

pub fn parse_duration_str(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    let parts: Vec<&str> = trimmed.split(':').collect();
    match parts.as_slice() {
        [m, s] => {
            let mins: u64 = m.parse().ok()?;
            let secs: u64 = s.parse().ok()?;
            if secs < 60 {
                Some((mins * 60 + secs) * 1000)
            } else {
                None
            }
        }
        [h, m, s] => {
            let hrs: u64 = h.parse().ok()?;
            let mins: u64 = m.parse().ok()?;
            let secs: u64 = s.parse().ok()?;
            if mins < 60 && secs < 60 {
                Some(((hrs * 3600) + (mins * 60) + secs) * 1000)
            } else {
                None
            }
        }
        _ => None,
    }
}

#[derive(Debug, Deserialize)]
struct ItunesResponse {
    results: Vec<ItunesItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItunesItem {
    track_id: Option<u64>,
    track_name: Option<String>,
    artist_name: Option<String>,
    collection_name: Option<String>,
    track_time_millis: Option<u64>,
    artwork_url100: Option<String>,
}

pub async fn search_itunes(client: &reqwest::Client, query: &str) -> Result<Vec<TrackInfo>, String> {
    let resp = client
        .get("https://itunes.apple.com/search")
        .query(&[
            ("media", "music"),
            ("entity", "song"),
            ("limit", "15"),
            ("term", query),
        ])
        .send()
        .await
        .map_err(|e| format!("Metadata search failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Metadata search HTTP {}", resp.status()));
    }

    let data: ItunesResponse = resp
        .json()
        .await
        .map_err(|e| format!("Metadata JSON parse failed: {e}"))?;

    let tracks = data
        .results
        .into_iter()
        .filter_map(|item| {
            let title = item.track_name?;
            let artist = item.artist_name.unwrap_or_else(|| String::from("Unknown Artist"));
            let album = item.collection_name.unwrap_or_else(|| String::from("Single"));
            let id = item
                .track_id
                .map(|v| format!("itunes:{v}"))
                .unwrap_or_else(|| format!("search:{artist}:{title}"));
            let cover_url = item
                .artwork_url100
                .map(|u| upgrade_artwork_url(&u));

            Some(TrackInfo {
                id: id.clone(),
                path: id,
                title,
                artist,
                album,
                duration_ms: item.track_time_millis.unwrap_or(0),
                cover_data_url: None,
                cover_url,
                source: String::from("search"),
                source_id: None,
                is_demo: false,
                cached: false,
            })
        })
        .collect();

    Ok(tracks)
}

/// Scores a candidate YouTube Music track against a target track's title, artist, and duration.
pub fn score_candidate(target: &TrackInfo, candidate: &TrackInfo) -> i32 {
    let mut score = 0_i32;

    let t_title = target.title.to_lowercase();
    let c_title = candidate.title.to_lowercase();
    let t_artist = target.artist.to_lowercase();
    let c_artist = candidate.artist.to_lowercase();

    if c_title == t_title {
        score += 50;
    } else if c_title.contains(&t_title) || t_title.contains(&c_title) {
        score += 25;
    }

    if c_artist == t_artist || c_artist.contains(&t_artist) || t_artist.contains(&c_artist) {
        score += 35;
    }

    if target.duration_ms > 0 && candidate.duration_ms > 0 {
        let diff_s = target.duration_ms.abs_diff(candidate.duration_ms) / 1000;
        if diff_s <= 2 {
            score += 40;
        } else if diff_s <= 5 {
            score += 20;
        } else if diff_s > 20 {
            score -= 40;
        }
    }

    for penalty_word in ["live", "remix", "cover", "karaoke", "slowed", "reverb", "sped up"] {
        if c_title.contains(penalty_word) && !t_title.contains(penalty_word) {
            score -= 35;
        }
    }

    score
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mm_ss_and_hh_mm_ss_durations() {
        assert_eq!(parse_duration_str("3:42"), Some(222_000));
        assert_eq!(parse_duration_str("1:02:10"), Some(3_730_000));
        assert_eq!(parse_duration_str("not a time"), None);
    }

    #[test]
    fn parses_ytm_innertube_song_renderer() {
        let sample = json!({
            "contents": {
                "tabbedSearchResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "musicShelfRenderer": {
                                            "contents": [{
                                                "musicResponsiveListItemRenderer": {
                                                    "playlistItemData": { "videoId": "dQw4w9WgXcQ" },
                                                    "thumbnail": {
                                                        "musicThumbnailRenderer": {
                                                            "thumbnail": {
                                                                "thumbnails": [
                                                                    { "url": "https://lh3.googleusercontent.com/abc=w120-h120-l90-rj" }
                                                                ]
                                                            }
                                                        }
                                                    },
                                                    "flexColumns": [
                                                        {
                                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                                "text": { "runs": [{ "text": "Never Gonna Give You Up" }] }
                                                            }
                                                        },
                                                        {
                                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                                "text": { "runs": [
                                                                    { "text": "Rick Astley" },
                                                                    { "text": " • " },
                                                                    { "text": "Whenever You Need Somebody" },
                                                                    { "text": " • " },
                                                                    { "text": "3:33" }
                                                                ] }
                                                            }
                                                        }
                                                    ]
                                                }
                                            }]
                                        }
                                    }]
                                }
                            }
                        }
                    }]
                }
            }
        });

        let tracks = parse_ytm_search_json(&sample);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].source_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(tracks[0].title, "Never Gonna Give You Up");
        assert_eq!(tracks[0].artist, "Rick Astley");
        assert_eq!(tracks[0].album, "Whenever You Need Somebody");
        assert_eq!(tracks[0].duration_ms, 213_000);
        assert!(tracks[0]
            .cover_url
            .as_deref()
            .unwrap()
            .ends_with("=w1200-h1200-l95-rj"));
        assert_eq!(
            upgrade_artwork_url("https://yt3.googleusercontent.com/xyz=s120-c-k-no"),
            "https://yt3.googleusercontent.com/xyz=s120-c-k-no".replace("=s120-c-k-no", "=w1200-h1200-l95-rj")
        );
        assert_eq!(
            upgrade_artwork_url("https://is1-ssl.mzstatic.com/image/thumb/100x100bb.jpg"),
            "https://is1-ssl.mzstatic.com/image/thumb/1200x1200bb.jpg"
        );
        assert_eq!(
            upgrade_artwork_url("https://i.scdn.co/image/ab67616d00004851deadbeef"),
            "https://i.scdn.co/image/ab67616d0000b273deadbeef"
        );
    }

    #[test]
    fn candidate_scorer_prefers_studio_duration_match() {
        let target = TrackInfo {
            id: "1".into(),
            path: "".into(),
            title: "Blinding Lights".into(),
            artist: "The Weeknd".into(),
            album: "After Hours".into(),
            duration_ms: 200_000,
            cover_data_url: None,
            cover_url: None,
            source: "search".into(),
            source_id: None,
            is_demo: false,
            cached: false,
        };
        let studio = TrackInfo {
            duration_ms: 201_000,
            ..target.clone()
        };
        let live = TrackInfo {
            title: "Blinding Lights (Live at Wembley)".into(),
            duration_ms: 250_000,
            ..target.clone()
        };
        assert!(score_candidate(&target, &studio) > score_candidate(&target, &live));
    }
}
