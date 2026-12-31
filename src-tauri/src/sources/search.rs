use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::models::TrackInfo;

const YTM_SEARCH_URL: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const YTM_SONGS_PARAMS: &str = "EgWKAQIIAWoKEAMQBBAJEAoQBQ==";
const YTM_CLIENT_VERSION: &str = "1.20250601.01.00";
const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

const JIOSAAVN_SEARCH_URL: &str = "https://www.jiosaavn.com/api.php";

const NOISE_KEYWORDS: &[&str] = &[
    "karaoke",
    "in the style of",
    "made popular by",
    "originally performed by",
    "tribute",
    "metal cover",
    "guitar cover",
    "drum cover",
    "piano cover",
    "piano ver",
    "covered by",
    "vocal version",
    "off vocal",
    "instrumental",
    "slowed",
    "reverb",
    "ultra slowed",
    "sped up",
    "speed up",
    "nightcore",
    "8d audio",
    "phonk",
    "lofi",
    "lo-fi",
    "edit audio",
    "ibiza lounge",
    "kidz bop",
    "party tyme",
    "cover",
    "remix",
    "mashup",
    "live at",
    "live on",
    "live version",
    "(live",
    "[live",
    "acoustic",
    "remaster",
    "workout music",
    "brawta mix",
    "ringtone",
    "カラオケ",
    "歌ってみた",
    "弾いてみた",
    "music box",
    "8-bit",
    "8bit",
    "chiptune",
    "orchestral",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YtmVideoType {
    /// Official Audio Track Video (studio master from record label)
    Atv,
    /// Official Music Video
    Omv,
    /// User-generated upload / cover / lyric video
    Ugc,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct YtmCandidate {
    pub track: TrackInfo,
    pub video_type: YtmVideoType,
    pub is_top_card: bool,
}

fn parse_music_video_type(raw: Option<&str>) -> YtmVideoType {
    match raw {
        Some("MUSIC_VIDEO_TYPE_ATV") => YtmVideoType::Atv,
        Some("MUSIC_VIDEO_TYPE_OMV") => YtmVideoType::Omv,
        Some("MUSIC_VIDEO_TYPE_UGC") => YtmVideoType::Ugc,
        _ => YtmVideoType::Unknown,
    }
}

#[derive(Debug, Clone)]
struct RankedTrack {
    track: TrackInfo,
    play_count: u64,
    is_top_card: bool,
    provider_bonus: i32,
}

/// Multi-provider music search querying YouTube Music (All + Songs), JioSaavn, and iTunes
/// concurrently, filtering karaoke/covers/slowed noise, deduplicating, and ranking originals first.
pub async fn search_music(client: &reqwest::Client, query: &str) -> Result<Vec<TrackInfo>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let (ytm_all_res, ytm_songs_res, saavn_res, itunes_res) = tokio::join!(
        search_ytm_all_ranked(client, trimmed),
        search_ytm_innertube(client, trimmed),
        search_jiosaavn_ranked(client, trimmed),
        search_itunes(client, trimmed)
    );

    let mut pool: Vec<RankedTrack> = Vec::new();
    let mut any_ok = false;

    if let Ok(items) = ytm_all_res {
        any_ok = true;
        pool.extend(items);
    }
    if let Ok(items) = ytm_songs_res {
        any_ok = true;
        for track in items {
            pool.push(RankedTrack {
                track,
                play_count: 0,
                is_top_card: false,
                provider_bonus: 18,
            });
        }
    }
    if let Ok(items) = saavn_res {
        any_ok = true;
        pool.extend(items);
    }
    if let Ok(items) = itunes_res {
        any_ok = true;
        for track in items {
            pool.push(RankedTrack {
                track,
                play_count: 0,
                is_top_card: false,
                provider_bonus: 10,
            });
        }
    }

    if !any_ok {
        return Err(String::from("All music search providers failed"));
    }

    Ok(merge_and_rank_results(trimmed, pool, 25))
}

async fn post_ytm_search(
    client: &reqwest::Client,
    query: &str,
    params: Option<&str>,
) -> Result<Value, String> {
    let mut body = json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": YTM_CLIENT_VERSION,
                "hl": "en",
                "gl": "US"
            }
        },
        "query": query
    });
    if let Some(p) = params {
        body["params"] = Value::String(p.to_string());
    }

    let resp = client
        .post(YTM_SEARCH_URL)
        .timeout(Duration::from_secs(7))
        .header("User-Agent", BROWSER_UA)
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("YTM search request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("YTM search HTTP {}", resp.status()));
    }

    resp.json::<Value>()
        .await
        .map_err(|e| format!("YTM search JSON parse failed: {e}"))
}

/// Queries YouTube Music unfiltered search returning rich `YtmCandidate` items with
/// `musicVideoType` (`ATV` official audio, `OMV` official MV, `UGC` user upload).
pub async fn search_ytm_candidates_all(
    client: &reqwest::Client,
    query: &str,
) -> Result<Vec<YtmCandidate>, String> {
    let root = post_ytm_search(client, query, None).await?;
    Ok(parse_ytm_all_candidates_json(&root))
}

/// Queries YouTube Music Songs filter returning rich `YtmCandidate` items with `musicVideoType`.
pub async fn search_ytm_candidates_songs(
    client: &reqwest::Client,
    query: &str,
) -> Result<Vec<YtmCandidate>, String> {
    let root = post_ytm_search(client, query, Some(YTM_SONGS_PARAMS)).await?;
    Ok(parse_ytm_shelf_candidates_json(&root))
}

async fn search_ytm_all_ranked(
    client: &reqwest::Client,
    query: &str,
) -> Result<Vec<RankedTrack>, String> {
    let root = post_ytm_search(client, query, None).await?;
    Ok(parse_ytm_all_search_json(&root))
}

pub async fn search_ytm_innertube(
    client: &reqwest::Client,
    query: &str,
) -> Result<Vec<TrackInfo>, String> {
    let root = post_ytm_search(client, query, Some(YTM_SONGS_PARAMS)).await?;
    Ok(parse_ytm_search_json(&root))
}

fn parse_ytm_all_candidates_json(root: &Value) -> Vec<YtmCandidate> {
    let mut out: Vec<YtmCandidate> = Vec::new();
    let mut seen_ids: Vec<String> = Vec::new();
    collect_ytm_card_candidates(root, &mut out, &mut seen_ids);
    for cand in parse_ytm_shelf_candidates_json(root) {
        if !seen_ids.contains(&cand.track.id) {
            seen_ids.push(cand.track.id.clone());
            out.push(cand);
        }
    }
    out
}

fn parse_ytm_shelf_candidates_json(root: &Value) -> Vec<YtmCandidate> {
    let mut out: Vec<YtmCandidate> = Vec::new();
    collect_candidate_renderers(root, &mut out);
    out
}

fn parse_ytm_all_search_json(root: &Value) -> Vec<RankedTrack> {
    parse_ytm_all_candidates_json(root)
        .into_iter()
        .map(|cand| {
            let bonus = match cand.video_type {
                YtmVideoType::Atv => 34,
                YtmVideoType::Omv => 22,
                YtmVideoType::Ugc => 6,
                YtmVideoType::Unknown => 16,
            };
            RankedTrack {
                track: cand.track,
                play_count: 0,
                is_top_card: cand.is_top_card,
                provider_bonus: bonus,
            }
        })
        .collect()
}

fn collect_ytm_card_candidates(
    node: &Value,
    out: &mut Vec<YtmCandidate>,
    seen_ids: &mut Vec<String>,
) {
    match node {
        Value::Object(map) => {
            if let Some(card) = map.get("musicCardShelfRenderer") {
                if let Some(cand) = parse_ytm_top_card(card) {
                    if !seen_ids.contains(&cand.track.id) {
                        seen_ids.push(cand.track.id.clone());
                        out.push(cand);
                    }
                }
            }
            for val in map.values() {
                collect_ytm_card_candidates(val, out, seen_ids);
            }
        }
        Value::Array(arr) => {
            for val in arr {
                collect_ytm_card_candidates(val, out, seen_ids);
            }
        }
        _ => {}
    }
}

fn parse_ytm_top_card(card: &Value) -> Option<YtmCandidate> {
    let video_id = card
        .pointer("/title/runs/0/navigationEndpoint/watchEndpoint/videoId")
        .or_else(|| card.pointer("/onTap/watchEndpoint/videoId"))
        .or_else(|| card.pointer("/buttons/0/buttonRenderer/command/watchEndpoint/videoId"))
        .and_then(|v| v.as_str())?
        .to_string();

    let mvt_raw = card
        .pointer("/title/runs/0/navigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
        .or_else(|| card.pointer("/onTap/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType"))
        .or_else(|| card.pointer("/buttons/0/buttonRenderer/command/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType"))
        .and_then(|v| v.as_str());
    let video_type = parse_music_video_type(mvt_raw);

    let raw_title = card
        .pointer("/title/runs")
        .and_then(|v| v.as_array())
        .map(|runs| {
            runs.iter()
                .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
                .collect::<String>()
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())?;

    let mut artist = String::from("YouTube Music");
    let mut album = String::from("YouTube Music");
    let mut duration_ms = 0_u64;
    let mut is_song_card = video_type == YtmVideoType::Atv;

    if let Some(sub_runs) = card.pointer("/subtitle/runs").and_then(|v| v.as_array()) {
        for r in sub_runs {
            if r.get("text").and_then(|t| t.as_str()).map(str::trim) == Some("Song") {
                is_song_card = true;
            }
        }
        let cleaned: Vec<&str> = sub_runs
            .iter()
            .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
            .map(str::trim)
            .filter(|s| {
                !s.is_empty()
                    && *s != "•"
                    && *s != "·"
                    && *s != ","
                    && !matches!(*s, "Song" | "Video" | "Single" | "EP")
                    && !s.to_ascii_lowercase().contains("views")
                    && !s.to_ascii_lowercase().contains("plays")
            })
            .collect();
        for item in &cleaned {
            if let Some(ms) = parse_duration_str(item) {
                duration_ms = ms;
            }
        }
        if let Some(first) = cleaned.iter().find(|s| parse_duration_str(s).is_none()) {
            artist = (*first).to_string();
        }
        let non_dur: Vec<&&str> = cleaned
            .iter()
            .filter(|s| parse_duration_str(s).is_none())
            .collect();
        if non_dur.len() >= 2 {
            album = (*non_dur[1]).to_string();
        }
    }

    // Only split "Artist - Title" on non-Song video/UGC cards (never break official
    // bilingual Song titles like "オトノケ - Otonoke" by Creepy Nuts!)
    let mut title = raw_title;
    if !is_song_card && video_type != YtmVideoType::Omv {
        let (split_title, parsed_artist) = split_artist_dash_title(&title);
        if let Some(a) = parsed_artist {
            title = split_title;
            artist = a;
        }
    }

    let cover_url = card
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())
        .map(upgrade_artwork_url);

    Some(YtmCandidate {
        track: TrackInfo {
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
        },
        video_type,
        is_top_card: true,
    })
}

fn split_artist_dash_title(raw: &str) -> (String, Option<String>) {
    if let Some((left, right)) = raw.split_once(" - ") {
        let a = left.trim();
        let t = right.trim();
        if !a.is_empty() && !t.is_empty() && a.len() <= 48 {
            return (t.to_string(), Some(a.to_string()));
        }
    }
    (raw.to_string(), None)
}

pub fn parse_ytm_search_json(root: &Value) -> Vec<TrackInfo> {
    parse_ytm_shelf_candidates_json(root)
        .into_iter()
        .map(|c| c.track)
        .collect()
}

fn collect_candidate_renderers(node: &Value, out: &mut Vec<YtmCandidate>) {
    match node {
        Value::Object(map) => {
            if let Some(renderer) = map.get("musicResponsiveListItemRenderer") {
                if let Some(cand) = parse_ytm_song_candidate(renderer) {
                    if !out.iter().any(|c| c.track.id == cand.track.id) {
                        out.push(cand);
                    }
                }
            }
            for val in map.values() {
                collect_candidate_renderers(val, out);
            }
        }
        Value::Array(arr) => {
            for val in arr {
                collect_candidate_renderers(val, out);
            }
        }
        _ => {}
    }
}

fn parse_ytm_song_candidate(renderer: &Value) -> Option<YtmCandidate> {
    let video_id = renderer
        .pointer("/playlistItemData/videoId")
        .or_else(|| renderer.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
        .and_then(|v| v.as_str())?
        .to_string();

    let mvt_raw = renderer
        .pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
        .or_else(|| renderer.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType"))
        .and_then(|v| v.as_str());
    let video_type = parse_music_video_type(mvt_raw);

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

            // Skip leading "Song" / "Video" badge and view counts if present
            let cleaned: Vec<&str> = parts
                .into_iter()
                .filter(|s| {
                    !matches!(*s, "Song" | "Video" | "Single" | "EP")
                        && !s.to_ascii_lowercase().contains("views")
                })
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

    Some(YtmCandidate {
        track: TrackInfo {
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
        },
        video_type,
        is_top_card: false,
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

fn unescape_html(raw: &str) -> String {
    raw.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Upgrades Google Music (`=w`/`=s`), Apple/iTunes (`100x100bb`/`600x600bb`),
/// JioSaavn (`50x50`/`150x150`), and Spotify CDN artwork URLs to crisp high-res squares.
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

    if trimmed.contains("saavncdn.com") {
        return trimmed
            .replace("-50x50.", "-500x500.")
            .replace("-150x150.", "-500x500.");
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

async fn search_jiosaavn_ranked(
    client: &reqwest::Client,
    query: &str,
) -> Result<Vec<RankedTrack>, String> {
    let resp = client
        .get(JIOSAAVN_SEARCH_URL)
        .timeout(Duration::from_secs(7))
        .header("User-Agent", BROWSER_UA)
        .query(&[
            ("__call", "search.getResults"),
            ("_format", "json"),
            ("_marker", "0"),
            ("api_version", "4"),
            ("ctx", "web6dot0"),
            ("q", query),
            ("n", "15"),
        ])
        .send()
        .await
        .map_err(|e| format!("JioSaavn search failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("JioSaavn search HTTP {}", resp.status()));
    }

    let root: Value = resp
        .json()
        .await
        .map_err(|e| format!("JioSaavn JSON parse failed: {e}"))?;

    Ok(parse_jiosaavn_search_json(&root))
}

fn parse_jiosaavn_search_json(root: &Value) -> Vec<RankedTrack> {
    let Some(items) = root.get("results").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    items
        .iter()
        .filter_map(|item| {
            let sid = item.get("id").and_then(|v| v.as_str())?.trim();
            let raw_title = item.get("title").and_then(|v| v.as_str())?.trim();
            if sid.is_empty() || raw_title.is_empty() {
                return None;
            }
            let title = unescape_html(raw_title);

            let primary_artists: Vec<String> = item
                .pointer("/more_info/artistMap/primary_artists")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
                        .map(|s| unescape_html(s.trim()))
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();

            let artist = if !primary_artists.is_empty() {
                primary_artists.join(", ")
            } else {
                item.get("subtitle")
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.split(" - ").next())
                    .map(|s| unescape_html(s.trim()))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| String::from("Unknown Artist"))
            };

            let album = item
                .pointer("/more_info/album")
                .and_then(|v| v.as_str())
                .map(|s| unescape_html(s.trim()))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| String::from("Single"));

            let duration_secs = item
                .pointer("/more_info/duration")
                .and_then(|v| {
                    v.as_u64()
                        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
                })
                .unwrap_or(0);

            let play_count = item
                .get("play_count")
                .and_then(|v| {
                    v.as_u64()
                        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
                })
                .unwrap_or(0);

            let cover_url = item
                .get("image")
                .and_then(|v| v.as_str())
                .map(upgrade_artwork_url);

            let id = format!("saavn:{sid}");
            Some(RankedTrack {
                track: TrackInfo {
                    id: id.clone(),
                    path: id,
                    title,
                    artist,
                    album,
                    duration_ms: duration_secs.saturating_mul(1000),
                    cover_data_url: None,
                    cover_url,
                    source: String::from("search"),
                    source_id: None,
                    is_demo: false,
                    cached: false,
                },
                play_count,
                is_top_card: false,
                provider_bonus: 24,
            })
        })
        .collect()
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
        .timeout(Duration::from_secs(7))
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

fn strip_parenthetical_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut depth_round = 0i32;
    let mut depth_square = 0i32;
    for ch in raw.chars() {
        match ch {
            '(' => depth_round += 1,
            ')' if depth_round > 0 => depth_round -= 1,
            '[' => depth_square += 1,
            ']' if depth_square > 0 => depth_square -= 1,
            _ if depth_round == 0 && depth_square == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn normalize_core_text(raw: &str) -> String {
    let stripped = strip_parenthetical_tags(raw).to_lowercase();
    let mut base = stripped
        .split(" feat.")
        .next()
        .unwrap_or(&stripped)
        .split(" ft.")
        .next()
        .unwrap_or(&stripped)
        .trim();

    // Only strip trailing " - <edition>" suffixes, NEVER destroy bilingual titles like "オトノケ - Otonoke"
    if let Some((left, right)) = base.rsplit_once(" - ") {
        let r = right.trim();
        let is_edition = [
            "single",
            "remaster",
            "remastered",
            "live",
            "acoustic",
            "instrumental",
            "radio edit",
            "slowed",
            "reverb",
            "sped up",
            "remix",
            "mono",
            "stereo",
            "from ",
            "edit",
            "version",
            "ver.",
            "deluxe",
        ]
        .iter()
        .any(|tag| r.starts_with(tag) || r.contains(tag));
        if is_edition && !left.trim().is_empty() {
            base = left.trim();
        }
    }

    base.chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Returns normalized full title plus each " - " segment so bilingual titles like
/// "オトノケ - Otonoke" match "Otonoke", "オトノケ", or "オトノケ - Otonoke".
fn title_match_variants(raw: &str) -> Vec<String> {
    let mut vars = Vec::new();
    let full = normalize_core_text(raw);
    if !full.is_empty() {
        vars.push(full);
    }
    let stripped = strip_parenthetical_tags(raw);
    if stripped.contains(" - ") {
        for part in stripped.split(" - ") {
            let p = normalize_core_text(part);
            if p.len() >= 2 && !vars.contains(&p) {
                vars.push(p);
            }
        }
    }
    vars
}

fn artist_matches_target(target_artist: &str, cand_artist: &str, cand_title: &str) -> bool {
    let t_pri = primary_artist_key(target_artist);
    if t_pri.is_empty() || t_pri == "unknown artist" || t_pri == "youtube music" {
        return true;
    }
    let c_norm = cand_artist
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let c_pri = primary_artist_key(cand_artist);
    if c_pri == t_pri || c_norm.contains(&t_pri) || (!c_pri.is_empty() && t_pri.contains(&c_pri)) {
        return true;
    }
    // Some YTM UGC/Video titles put the artist in the title (e.g. "Drake - One Dance")
    let ct_norm = cand_title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let is_cover_attr = cand_title.to_lowercase().contains("originally performed by")
        || cand_title.to_lowercase().contains("in the style of")
        || cand_title.to_lowercase().contains("made popular by")
        || cand_title.to_lowercase().contains("cover")
        || cand_title.to_lowercase().contains("karaoke")
        || cand_title.to_lowercase().contains("カラオケ");
    !is_cover_attr && (ct_norm.starts_with(&t_pri) || ct_norm.contains(&format!(" {t_pri} ")))
}

fn primary_artist_key(raw: &str) -> String {
    let lower = raw.to_lowercase();
    let first = lower
        .split(',')
        .next()
        .unwrap_or(&lower)
        .split(" & ")
        .next()
        .unwrap_or(&lower)
        .split(" feat.")
        .next()
        .unwrap_or(&lower)
        .split(" ft.")
        .next()
        .unwrap_or(&lower);
    first
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_noise_variant(title_lower: &str, artist_lower: &str, album_lower: &str, query_lower: &str) -> i32 {
    let mut penalty = 0_i32;
    let combined = format!("{title_lower} {artist_lower} {album_lower}");
    for kw in NOISE_KEYWORDS {
        if !query_lower.contains(kw) && combined.contains(kw) {
            penalty += if matches!(*kw, "karaoke" | "in the style of" | "made popular by" | "originally performed by" | "kidz bop" | "party tyme" | "metal cover") {
                120
            } else {
                55
            };
        }
    }
    penalty
}

fn score_search_item(query_lower: &str, query_norm: &str, item: &RankedTrack) -> i32 {
    let t_lower = item.track.title.to_lowercase();
    let a_lower = item.track.artist.to_lowercase();
    let al_lower = item.track.album.to_lowercase();
    let t_norm = normalize_core_text(&item.track.title);
    let full_norm = format!("{t_norm} {}", primary_artist_key(&item.track.artist));

    let mut score = item.provider_bonus;

    if t_norm == query_norm {
        score += 120;
    } else if full_norm == query_norm {
        score += 130;
    } else if t_lower.starts_with(query_lower) {
        score += 75;
    } else if t_norm.starts_with(query_norm) {
        score += 65;
    } else if t_norm.contains(query_norm) {
        score += 42;
    } else {
        let q_words: Vec<&str> = query_norm.split_whitespace().collect();
        if !q_words.is_empty() {
            let matches = q_words
                .iter()
                .filter(|w| full_norm.contains(**w) || a_lower.contains(**w))
                .count();
            score += ((matches * 60) / q_words.len()) as i32;
        }
    }

    if !query_norm.is_empty() && a_lower.contains(query_norm) {
        score += 25;
    }

    if item.is_top_card {
        score += 45;
    }

    // Play-count signal from JioSaavn strongly separates iconic originals from obscurity/covers
    if item.play_count > 0 {
        let log_plays = (item.play_count as f64).log10();
        score += (log_plays * 14.0).round() as i32;
    }

    // Prefer crisp full-length songs over ultra-short edits/loops unless requested
    if item.track.duration_ms > 0 && item.track.duration_ms < 85_000 {
        score -= 40;
    }

    score -= is_noise_variant(&t_lower, &a_lower, &al_lower, query_lower);

    score
}

fn merge_and_rank_results(query: &str, pool: Vec<RankedTrack>, limit: usize) -> Vec<TrackInfo> {
    let query_lower = query.trim().to_lowercase();
    let query_norm = normalize_core_text(query);

    let mut scored: Vec<(i32, RankedTrack)> = pool
        .into_iter()
        .map(|item| (score_search_item(&query_lower, &query_norm, &item), item))
        .collect();

    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.play_count.cmp(&a.1.play_count))
            .then_with(|| b.1.track.source_id.is_some().cmp(&a.1.track.source_id.is_some()))
    });

    // Deduplicate by (normalized core title, primary artist) while keeping highest score
    // and filling missing artwork from lower-ranked duplicate entries.
    let mut best_by_key: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<TrackInfo> = Vec::with_capacity(limit.min(scored.len()));

    for (_score, item) in scored {
        let core_t = normalize_core_text(&item.track.title);
        let core_a = primary_artist_key(&item.track.artist);
        let key = if core_t.is_empty() {
            item.track.id.clone()
        } else {
            format!("{core_t}::{core_a}")
        };

        if let Some(&idx) = best_by_key.get(&key) {
            if out[idx].cover_url.is_none() && item.track.cover_url.is_some() {
                out[idx].cover_url = item.track.cover_url;
            }
            if out[idx].duration_ms == 0 && item.track.duration_ms > 0 {
                out[idx].duration_ms = item.track.duration_ms;
            }
            continue;
        }

        if out.len() >= limit {
            continue;
        }
        best_by_key.insert(key, out.len());
        out.push(item.track);
    }

    out
}

pub const MIN_PLAYBACK_MATCH_SCORE: i32 = 20;

/// Scores a rich `YtmCandidate` (with `musicVideoType`) against a target track,
/// strongly preferring official studio audio (`ATV`) > official MV (`OMV`) > UGC,
/// rejecting mismatched songs/covers, and respecting explicit cover/remix/live targets.
pub fn score_ytm_candidate(target: &TrackInfo, candidate: &YtmCandidate) -> i32 {
    let base = score_candidate(target, &candidate.track);
    if base <= -400 {
        return base;
    }

    let artist_ok = artist_matches_target(
        &target.artist,
        &candidate.track.artist,
        &candidate.track.title,
    );
    let type_adj = match candidate.video_type {
        YtmVideoType::Atv if artist_ok => 48,
        YtmVideoType::Atv => -30,
        YtmVideoType::Omv if artist_ok => 22,
        YtmVideoType::Omv => -20,
        YtmVideoType::Ugc if artist_ok => -10,
        YtmVideoType::Ugc => -35,
        YtmVideoType::Unknown => 0,
    };

    let card_adj = if candidate.is_top_card && artist_ok {
        16
    } else {
        0
    };

    base + type_adj + card_adj
}

/// Scores a candidate YouTube Music track against a target track's title, artist, and duration.
pub fn score_candidate(target: &TrackInfo, candidate: &TrackInfo) -> i32 {
    let t_title = target.title.to_lowercase();
    let c_title = candidate.title.to_lowercase();
    let c_artist = candidate.artist.to_lowercase();
    let t_variants = title_match_variants(&target.title);
    let c_variants = title_match_variants(&candidate.title);

    // Compute best title match across bilingual/dual-script segments
    let mut title_score = 0_i32;
    let exact_raw = c_title.trim() == t_title.trim();
    if exact_raw {
        title_score = 95;
    } else {
        for tv in &t_variants {
            for cv in &c_variants {
                if cv == tv {
                    title_score = title_score.max(85);
                } else if cv.contains(tv.as_str()) || tv.contains(cv.as_str()) {
                    let shorter = cv.len().min(tv.len()) as f32;
                    let longer = cv.len().max(tv.len()).max(1) as f32;
                    if shorter / longer >= 0.45 {
                        title_score = title_score.max(50);
                    }
                }
            }
        }
    }

    // Never match a totally different song (e.g. "Chxxai" when looking for "Otonoke")
    if title_score == 0 {
        return -500;
    }

    let mut score = title_score;

    let artist_ok = artist_matches_target(&target.artist, &candidate.artist, &candidate.title);
    if artist_ok {
        score += 55;
    } else {
        // Strong penalty so another artist's cover/karaoke never beats the target artist
        score -= 95;
    }

    if target.duration_ms > 0 && candidate.duration_ms > 0 {
        let diff_s = target.duration_ms.abs_diff(candidate.duration_ms) / 1000;
        if diff_s <= 3 {
            score += 40;
        } else if diff_s <= 6 {
            score += 20;
        } else if diff_s > 25 {
            score -= 80;
        } else if diff_s > 12 {
            score -= 30;
        }
    }

    let target_ctx = format!("{t_title} {}", target.album.to_lowercase());
    score -= is_noise_variant(&c_title, &c_artist, &candidate.album.to_lowercase(), &target_ctx);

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
            upgrade_artwork_url("https://c.saavncdn.com/521/Views-150x150.jpg"),
            "https://c.saavncdn.com/521/Views-500x500.jpg"
        );
        assert_eq!(
            upgrade_artwork_url("https://i.scdn.co/image/ab67616d00004851deadbeef"),
            "https://i.scdn.co/image/ab67616d0000b273deadbeef"
        );
    }

    #[test]
    fn parses_ytm_top_card_and_jiosaavn_and_ranks_original_first() {
        let top_card = json!({
            "musicCardShelfRenderer": {
                "title": {
                    "runs": [{
                        "text": "Drake - One Dance (Lyrics) ft. Wizkid & Kyla",
                        "navigationEndpoint": { "watchEndpoint": { "videoId": "ki0Ocze98U8" } }
                    }]
                },
                "subtitle": {
                    "runs": [{ "text": "Video" }, { "text": " • " }, { "text": "Billion Stars" }, { "text": " • " }, { "text": "454M views" }, { "text": " • " }, { "text": "2:55" }]
                }
            }
        });
        let saavn = json!({
            "results": [
                {
                    "id": "xKlnh38y",
                    "title": "One Dance",
                    "subtitle": "Drake ft. Wizkid, Kyla - Views",
                    "play_count": "24922579",
                    "image": "https://c.saavncdn.com/521/Views-150x150.jpg",
                    "more_info": {
                        "album": "Views",
                        "duration": "174",
                        "artistMap": {
                            "primary_artists": [{ "name": "Drake" }]
                        }
                    }
                },
                {
                    "id": "slowed1",
                    "title": "One Dance (Slowed + Reverb)",
                    "play_count": "57752",
                    "more_info": {
                        "album": "Slowed",
                        "duration": "174",
                        "artistMap": { "primary_artists": [{ "name": "Tazzy" }] }
                    }
                }
            ]
        });

        let mut pool = parse_ytm_all_search_json(&top_card);
        pool.extend(parse_jiosaavn_search_json(&saavn));
        pool.push(RankedTrack {
            track: TrackInfo {
                id: "yt:karaoke".into(),
                path: "".into(),
                title: "One Dance (In the Style of Drake) [Karaoke Version]".into(),
                artist: "Party Tyme".into(),
                album: "Karaoke".into(),
                duration_ms: 175_000,
                cover_data_url: None,
                cover_url: None,
                source: "youtube".into(),
                source_id: Some("karaoke123".into()),
                is_demo: false,
                cached: false,
            },
            play_count: 0,
            is_top_card: false,
            provider_bonus: 18,
        });

        let ranked = merge_and_rank_results("one dance", pool, 10);
        assert_eq!(ranked[0].artist, "Drake");
        assert_eq!(ranked[0].title, "One Dance");
        assert_eq!(
            ranked.iter().filter(|t| t.artist == "Drake" && normalize_core_text(&t.title) == "one dance").count(),
            1,
            "duplicate Drake One Dance entries must be merged"
        );
        assert!(ranked.last().unwrap().title.contains("Karaoke"));
    }

    #[test]
    fn official_audio_matcher_picks_atv_and_respects_explicit_covers() {
        let target = TrackInfo {
            id: "sp:otonoke".into(),
            path: "".into(),
            title: "オトノケ - Otonoke".into(),
            artist: "Creepy Nuts".into(),
            album: "LEGION".into(),
            duration_ms: 185_000,
            cover_data_url: None,
            cover_url: None,
            source: "spotify".into(),
            source_id: Some("otonoke".into()),
            is_demo: false,
            cached: false,
        };
        let official_atv = YtmCandidate {
            track: TrackInfo {
                id: "yt:W0dsUNS4RT8".into(),
                source_id: Some("W0dsUNS4RT8".into()),
                source: "youtube".into(),
                duration_ms: 187_000,
                ..target.clone()
            },
            video_type: YtmVideoType::Atv,
            is_top_card: false,
        };
        let official_omv = YtmCandidate {
            track: TrackInfo {
                id: "yt:tRwHpyOq4P4".into(),
                source_id: Some("tRwHpyOq4P4".into()),
                title: "オトノケ".into(),
                source: "youtube".into(),
                duration_ms: 196_000,
                ..target.clone()
            },
            video_type: YtmVideoType::Omv,
            is_top_card: true,
        };
        let wrong_song = YtmCandidate {
            track: TrackInfo {
                id: "yt:iWLrvytcUcI".into(),
                source_id: Some("iWLrvytcUcI".into()),
                title: "ちゅだい - Chxxai".into(),
                source: "youtube".into(),
                duration_ms: 100_000,
                ..target.clone()
            },
            video_type: YtmVideoType::Atv,
            is_top_card: false,
        };
        let cover = YtmCandidate {
            track: TrackInfo {
                id: "yt:H6aGQ74uhJM".into(),
                source_id: Some("H6aGQ74uhJM".into()),
                title: "Otonoke (オトノケ) (Live Version)".into(),
                artist: "Ironmouse, shirobeats & ThunderScott".into(),
                album: "Club Ironmouse".into(),
                source: "youtube".into(),
                duration_ms: 184_000,
                ..target.clone()
            },
            video_type: YtmVideoType::Atv,
            is_top_card: false,
        };
        let karaoke = YtmCandidate {
            track: TrackInfo {
                id: "yt:th--n5zELU8".into(),
                source_id: Some("th--n5zELU8".into()),
                title: "オトノケ - Otonoke +3KEY（カラオケ）[Originally Performed By Creepy Nuts]".into(),
                artist: "Karaoke Manekineko".into(),
                album: "Otonoke (Karaoke)".into(),
                source: "youtube".into(),
                duration_ms: 193_000,
                ..target.clone()
            },
            video_type: YtmVideoType::Atv,
            is_top_card: false,
        };

        assert!(score_ytm_candidate(&target, &official_atv) > score_ytm_candidate(&target, &official_omv));
        assert!(score_ytm_candidate(&target, &official_atv) > MIN_PLAYBACK_MATCH_SCORE);
        assert!(score_ytm_candidate(&target, &wrong_song) < MIN_PLAYBACK_MATCH_SCORE);
        assert!(score_ytm_candidate(&target, &cover) < MIN_PLAYBACK_MATCH_SCORE);
        assert!(score_ytm_candidate(&target, &karaoke) < MIN_PLAYBACK_MATCH_SCORE);

        // When user explicitly asks for Ironmouse's Live Version, pick Ironmouse's track!
        let cover_target = cover.track.clone();
        assert!(score_ytm_candidate(&cover_target, &cover) > score_ytm_candidate(&cover_target, &official_atv));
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
