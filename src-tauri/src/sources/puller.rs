use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::oneshot;

use crate::models::TrackInfo;
use crate::sources::accounts::build_sapisidhash;
use crate::sources::search::{
    score_ytm_candidate, search_ytm_candidates_all, search_ytm_candidates_songs,
    MIN_PLAYBACK_MATCH_SCORE,
};

const INNERTUBE_PLAYER_URL: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
const INNERTUBE_YTM_PLAYER_URL: &str =
    "https://music.youtube.com/youtubei/v1/player?prettyPrint=false";
const YTM_ORIGIN: &str = "https://music.youtube.com";
const YTM_CLIENT_NAME: &str = "WEB_REMIX";
const YTM_CLIENT_VERSION: &str = "1.20241127.01.00";
const YTM_WEB_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const SW_JS_DATA_URL: &str = "https://www.youtube.com/sw.js_data";
const YTM_PLAYER_JS_TTL: Duration = Duration::from_secs(3600);

const PIPED_INSTANCES: &[&str] = &[
    "https://pipedapi.kavin.rocks",
    "https://pipedapi.tokhmi.xyz",
    "https://pipedapi.adminforge.de",
];

#[derive(Debug, Clone)]
pub struct ResolvedStream {
    pub url: String,
    pub ext: String,
    pub content_length: Option<u64>,
    pub bitrate_kbps: Option<u32>,
    pub loudness_db: Option<f32>,
    pub headers: HashMap<String, String>,
    pub video_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtmCipherRequest {
    pub req_id: u64,
    pub js_url: String,
    pub base_js: Option<String>,
    pub alr_fn: String,
    pub raw_url: String,
    pub sp: String,
    pub s: String,
}

type CipherEmitterFn = Arc<dyn Fn(YtmCipherRequest) + Send + Sync>;
static CIPHER_EMITTER: OnceLock<CipherEmitterFn> = OnceLock::new();
static NEXT_CIPHER_REQ_ID: AtomicU64 = AtomicU64::new(1);
static PENDING_CIPHERS: Mutex<Option<HashMap<u64, oneshot::Sender<Result<String, String>>>>> =
    Mutex::new(None);
static WARMED_JS_URL: Mutex<Option<String>> = Mutex::new(None);

#[derive(Clone)]
struct CachedYtmPlayerJs {
    js_url: String,
    sts: u64,
    alr_fn: String,
    base_js: String,
    fetched_at: Instant,
}

static YTM_PLAYER_JS_CACHE: Mutex<Option<CachedYtmPlayerJs>> = Mutex::new(None);

/// Registers the Tauri event emitter used to evaluate `base.js` cipher + `n` transforms in WebView2.
pub fn register_ytm_cipher_emitter<F>(emitter: F)
where
    F: Fn(YtmCipherRequest) + Send + Sync + 'static,
{
    let _ = CIPHER_EMITTER.set(Arc::new(emitter));
}

pub fn has_ytm_cipher_bridge() -> bool {
    CIPHER_EMITTER.get().is_some()
}

/// Receives a resolved URL (or error) from the frontend cipher sandbox and wakes the awaiting request.
pub fn submit_ytm_cipher_result(req_id: u64, url: Option<String>, error: Option<String>) {
    let tx = PENDING_CIPHERS
        .lock()
        .ok()
        .and_then(|mut g| g.as_mut().and_then(|m| m.remove(&req_id)));
    if let Some(tx) = tx {
        let res = match url {
            Some(u) if !u.trim().is_empty() => Ok(u),
            _ => Err(error.unwrap_or_else(|| String::from("YTM cipher bridge failed"))),
        };
        let _ = tx.send(res);
    }
}

static YTM_SESSION_CACHE: Mutex<Option<(String, String)>> = Mutex::new(None);

/// Syncs the connected YouTube Music `(cookie_header, sapisid)` credentials into the stream resolver
/// so InnerTube player calls can unlock 256 kbps AAC (`itag 141`) for YTM Premium accounts.
pub fn set_ytm_session(session: Option<(String, String)>) {
    if let Ok(mut guard) = YTM_SESSION_CACHE.lock() {
        *guard = session.filter(|(c, s)| !c.trim().is_empty() && !s.trim().is_empty());
    }
}

/// Returns `true` when an authenticated YouTube Music session is configured for stream resolution.
pub fn has_ytm_session() -> bool {
    YTM_SESSION_CACHE
        .lock()
        .map(|g| g.is_some())
        .unwrap_or(false)
}

fn get_ytm_auth_headers() -> Option<(String, String)> {
    let guard = YTM_SESSION_CACHE.lock().ok()?;
    let (cookie_header, sapisid) = guard.as_ref()?;
    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let auth = build_sapisidhash(sapisid, unix_secs);
    Some((cookie_header.clone(), auth))
}

const VISITOR_DATA_TTL: Duration = Duration::from_secs(300);
const VISITOR_ID_URL: &str = "https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false";

struct CachedVisitorData {
    value: String,
    fetched_at: Instant,
}

static VISITOR_DATA_CACHE: Mutex<Option<CachedVisitorData>> = Mutex::new(None);

pub fn invalidate_visitor_data() {
    if let Ok(mut guard) = VISITOR_DATA_CACHE.lock() {
        *guard = None;
    }
}

async fn get_visitor_data(client: &reqwest::Client) -> String {
    if let Ok(guard) = VISITOR_DATA_CACHE.lock() {
        if let Some(ref cached) = *guard {
            if cached.fetched_at.elapsed() < VISITOR_DATA_TTL && !cached.value.is_empty() {
                return cached.value.clone();
            }
        }
    }

    refresh_visitor_data(client).await
}

async fn refresh_visitor_data(client: &reqwest::Client) -> String {
    invalidate_visitor_data();
    let fetched = match fetch_visitor_data(client).await {
        Some(v) if !v.is_empty() => v,
        _ => fetch_visitor_id_endpoint(client).await.unwrap_or_default(),
    };
    if !fetched.is_empty() {
        if let Ok(mut guard) = VISITOR_DATA_CACHE.lock() {
            *guard = Some(CachedVisitorData {
                value: fetched.clone(),
                fetched_at: Instant::now(),
            });
        }
    }
    fetched
}

async fn fetch_visitor_id_endpoint(client: &reqwest::Client) -> Option<String> {
    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250101.00.00",
                "hl": "en",
                "gl": "US"
            }
        }
    });
    let resp = client
        .post(VISITOR_ID_URL)
        .timeout(Duration::from_secs(8))
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .json(&body)
        .send()
        .await
        .ok()?;
    let root: Value = resp.json().await.ok()?;
    root.pointer("/responseContext/visitorData")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

async fn fetch_visitor_data(client: &reqwest::Client) -> Option<String> {
    let text = client
        .get(SW_JS_DATA_URL)
        .timeout(Duration::from_secs(8))
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;
    extract_visitor_data_token(&text)
}

pub fn extract_visitor_data_token(raw: &str) -> Option<String> {
    let start = raw.find("\"Cg")?;
    let rest = &raw[start + 1..];
    let end = rest.find('"')?;
    let token = &rest[..end];
    if token.len() >= 12 {
        Some(token.to_string())
    } else {
        None
    }
}

async fn gather_ytm_match_candidates(
    client: &reqwest::Client,
    track: &TrackInfo,
) -> Vec<(i32, crate::sources::search::YtmCandidate)> {
    let query = format!("{} - {}", track.artist, track.title);
    let (all_res, songs_res) = tokio::join!(
        search_ytm_candidates_all(client, &query),
        search_ytm_candidates_songs(client, &query)
    );
    let mut merged: Vec<crate::sources::search::YtmCandidate> = Vec::new();
    if let Ok(items) = songs_res {
        merged.extend(items);
    }
    if let Ok(items) = all_res {
        for item in items {
            if !merged.iter().any(|c| c.track.source_id == item.track.source_id) {
                merged.push(item);
            }
        }
    }
    let mut scored: Vec<(i32, crate::sources::search::YtmCandidate)> = merged
        .into_iter()
        .map(|c| (score_ytm_candidate(track, &c), c))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored
}

pub async fn resolve_video_id(
    client: &reqwest::Client,
    track: &TrackInfo,
) -> Result<String, String> {
    if matches!(track.source.as_str(), "ytm" | "youtube") {
        if let Some(id) = track.source_id.as_ref().filter(|s| !s.is_empty()) {
            return Ok(id.clone());
        }
    }

    let query = format!("{} - {}", track.artist, track.title);
    let scored = gather_ytm_match_candidates(client, track).await;
    let best = scored
        .into_iter()
        .find(|(score, c)| *score >= MIN_PLAYBACK_MATCH_SCORE && c.track.source_id.is_some())
        .and_then(|(_, c)| c.track.source_id)
        .ok_or_else(|| format!("No accurate official audio match found for \"{query}\""))?;
    Ok(best)
}

async fn probe_stream_past_1mb(client: &reqwest::Client, resolved: &ResolvedStream) -> bool {
    if resolved
        .content_length
        .map(|len| len <= 1_048_576)
        .unwrap_or(false)
    {
        return true;
    }
    let mut req = client
        .get(&resolved.url)
        .timeout(Duration::from_secs(8))
        .header("Range", "bytes=1048576-1048576");
    for (k, v) in &resolved.headers {
        req = req.header(k.as_str(), v.as_str());
    }
    match req.send().await {
        Ok(resp) => resp.status().is_success(),
        Err(_) => false,
    }
}

pub async fn resolve_audio_stream_for_video_with_options(
    client: &reqwest::Client,
    video_id: &str,
    allow_premium: bool,
) -> Result<ResolvedStream, String> {
    let visitor_data = get_visitor_data(client).await;
    let mut last_err = String::new();

    // 0. Authenticated YouTube Music Premium (WEB_REMIX + cookie/SAPISIDHASH + base.js cipher/n bridge -> itag 141 / 256 kbps AAC)
    if allow_premium {
        if let Some(ytm_auth) = get_ytm_auth_headers() {
            if has_ytm_cipher_bridge() {
                match extract_innertube_web_remix(client, video_id, &visitor_data, &ytm_auth).await {
                    Ok((resolved, itag)) => {
                        let is_premium_stream =
                            itag == Some(141) || resolved.bitrate_kbps.unwrap_or(0) >= 200;
                        if is_premium_stream {
                            if probe_stream_past_1mb(client, &resolved).await {
                                return Ok(resolved);
                            }
                            last_err = String::from("WEB_REMIX: CDN blocked stream past 1 MiB (403)");
                        } else {
                            last_err = format!(
                                "WEB_REMIX: non-Premium stream ({} kbps, fallback to VisionOS)",
                                resolved.bitrate_kbps.unwrap_or(0)
                            );
                        }
                    }
                    Err(e) => {
                        last_err = format!("WEB_REMIX: {e}");
                    }
                }
            }
        }
    }

    // 1. Primary: Native Rust InnerTube VISIONOS client (returns direct audio/mp4 M4A URLs supporting full Range 206)
    match extract_innertube_visionos(client, video_id, &visitor_data).await {
        Ok(resolved) => return Ok(resolved),
        Err(e) => {
            last_err = if last_err.is_empty() {
                e
            } else {
                format!("{last_err} | VISIONOS: {e}")
            };
        }
    }

    // 1b. If VISIONOS failed (stale/empty visitorData or transient bot check), refresh visitorData and retry VISIONOS once
    let fresh_vd = refresh_visitor_data(client).await;
    if !fresh_vd.is_empty() && fresh_vd != visitor_data {
        match extract_innertube_visionos(client, video_id, &fresh_vd).await {
            Ok(resolved) => return Ok(resolved),
            Err(e) => last_err = format!("{last_err} | VISIONOS-retry: {e}"),
        }
    }

    // 2. Secondary: Native Rust InnerTube IOS client (only accept if it survives past 1 MiB, since un-tokenized IOS often 403s at 1 MiB)
    match extract_innertube_ios(client, video_id, &fresh_vd).await {
        Ok(resolved) if probe_stream_past_1mb(client, &resolved).await => return Ok(resolved),
        Ok(_) => {
            last_err = format!("{last_err} | IOS: CDN blocked stream past 1 MiB (403)");
        }
        Err(e) => last_err = format!("{last_err} | IOS: {e}"),
    }

    // 3. Fallback: Federated Piped JSON audio endpoints
    match extract_with_piped(client, video_id).await {
        Ok(resolved) => return Ok(resolved),
        Err(e) => last_err = format!("{last_err} | Piped: {e}"),
    }

    Err(last_err)
}

pub async fn resolve_audio_stream_with_options(
    client: &reqwest::Client,
    track: &TrackInfo,
    allow_premium: bool,
) -> Result<ResolvedStream, String> {
    let video_id = resolve_video_id(client, track).await?;
    let last_err = match resolve_audio_stream_for_video_with_options(client, &video_id, allow_premium).await {
        Ok(resolved) => return Ok(resolved),
        Err(e) => e,
    };

    // If the primary video ID is region/bot-blocked, only try alternate matches that
    // actually match the SAME song and artist (never fall back to a cover or different song).
    if !track.title.trim().is_empty() {
        let scored = gather_ytm_match_candidates(client, track).await;
        let mut tried = 0usize;
        for (score, cand) in scored {
            if score < MIN_PLAYBACK_MATCH_SCORE {
                break;
            }
            let Some(alt_id) = cand.track.source_id.filter(|id| !id.is_empty() && id != &video_id)
            else {
                continue;
            };
            tried += 1;
            if let Ok(resolved) = resolve_audio_stream_for_video_with_options(client, &alt_id, allow_premium).await {
                return Ok(resolved);
            }
            if tried >= 2 {
                break;
            }
        }
    }

    Err(format!(
        "Could not resolve direct audio stream for \"{} - {}\" ({last_err})",
        track.artist, track.title
    ))
}

async fn extract_innertube_visionos(
    client: &reqwest::Client,
    video_id: &str,
    visitor_data: &str,
) -> Result<ResolvedStream, String> {
    let ua = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
    let body = json!({
        "context": {
            "client": {
                "clientName": "VISIONOS",
                "clientVersion": "0.1",
                "deviceMake": "Apple",
                "deviceModel": "RealityDevice14,1",
                "osName": "visionOS",
                "osVersion": "2.0",
                "hl": "en",
                "gl": "US",
                "visitorData": visitor_data
            }
        },
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true
    });

    call_innertube_player(client, video_id, None, None, ua, visitor_data, body).await
}

async fn extract_innertube_ios(
    client: &reqwest::Client,
    video_id: &str,
    visitor_data: &str,
) -> Result<ResolvedStream, String> {
    let ua = "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";
    let body = json!({
        "context": {
            "client": {
                "clientName": "IOS",
                "clientVersion": "20.10.4",
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "en",
                "gl": "US",
                "visitorData": visitor_data
            }
        },
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true
    });

    call_innertube_player(
        client,
        video_id,
        Some("5"),
        Some("20.10.4"),
        ua,
        visitor_data,
        body,
    )
    .await
}

async fn extract_innertube_web_remix(
    client: &reqwest::Client,
    video_id: &str,
    visitor_data: &str,
    ytm_auth: &(String, String),
) -> Result<(ResolvedStream, Option<u64>), String> {
    let player_js = fetch_ytm_player_js(client).await?;
    let body = json!({
        "context": {
            "client": {
                "clientName": YTM_CLIENT_NAME,
                "clientVersion": YTM_CLIENT_VERSION,
                "hl": "en",
                "gl": "US",
                "visitorData": visitor_data
            }
        },
        "playbackContext": {
            "contentPlaybackContext": {
                "html5Preference": "HTML5_PREF_WANTS",
                "signatureTimestamp": player_js.sts
            }
        },
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true
    });

    let mut req = client
        .post(INNERTUBE_YTM_PLAYER_URL)
        .timeout(Duration::from_secs(12))
        .header("User-Agent", YTM_WEB_UA)
        .header("X-YouTube-Client-Name", "67")
        .header("X-YouTube-Client-Version", YTM_CLIENT_VERSION)
        .header("Origin", YTM_ORIGIN)
        .header("X-Origin", YTM_ORIGIN)
        .header("Referer", "https://music.youtube.com/")
        .header("X-Goog-AuthUser", "0")
        .header("Cookie", &ytm_auth.0)
        .header("Authorization", &ytm_auth.1)
        .json(&body);

    if !visitor_data.is_empty() {
        req = req.header("X-Goog-Visitor-Id", visitor_data);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("WEB_REMIX player request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("WEB_REMIX player HTTP {}", resp.status()));
    }

    let root: Value = resp
        .json()
        .await
        .map_err(|e| format!("WEB_REMIX player JSON parse failed: {e}"))?;

    let cand = pick_best_m4a_or_cipher(&root).ok_or_else(|| {
        let reason = root
            .pointer("/playabilityStatus/reason")
            .and_then(|v| v.as_str())
            .unwrap_or("No audio/mp4 format returned by WEB_REMIX");
        reason.to_string()
    })?;

    let final_url = solve_ytm_cipher_via_bridge(
        &player_js,
        cand.raw_url,
        cand.sp,
        cand.s,
    )
    .await?;

    let mut headers = HashMap::new();
    headers.insert(String::from("User-Agent"), YTM_WEB_UA.to_string());
    headers.insert(String::from("Origin"), YTM_ORIGIN.to_string());
    headers.insert(
        String::from("Referer"),
        String::from("https://music.youtube.com/"),
    );

    Ok((
        ResolvedStream {
            url: final_url,
            ext: String::from("m4a"),
            content_length: cand.content_length,
            bitrate_kbps: cand.bitrate_kbps,
            loudness_db: cand.loudness_db,
            headers,
            video_id: video_id.to_string(),
        },
        cand.itag,
    ))
}

async fn solve_ytm_cipher_via_bridge(
    player_js: &CachedYtmPlayerJs,
    raw_url: String,
    sp: String,
    s: String,
) -> Result<String, String> {
    let already_warmed = WARMED_JS_URL
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .map(|u| u == player_js.js_url)
        .unwrap_or(false);

    match dispatch_cipher_once(player_js, !already_warmed, &raw_url, &sp, &s).await {
        Ok(url) => {
            if let Ok(mut g) = WARMED_JS_URL.lock() {
                *g = Some(player_js.js_url.clone());
            }
            Ok(url)
        }
        Err(err) if err == "NEED_BASE_JS" && already_warmed => {
            let url = dispatch_cipher_once(player_js, true, &raw_url, &sp, &s).await?;
            if let Ok(mut g) = WARMED_JS_URL.lock() {
                *g = Some(player_js.js_url.clone());
            }
            Ok(url)
        }
        Err(err) => Err(err),
    }
}

async fn dispatch_cipher_once(
    player_js: &CachedYtmPlayerJs,
    include_base_js: bool,
    raw_url: &str,
    sp: &str,
    s: &str,
) -> Result<String, String> {
    let emitter = CIPHER_EMITTER
        .get()
        .cloned()
        .ok_or_else(|| String::from("YTM cipher bridge not initialized"))?;

    let req_id = NEXT_CIPHER_REQ_ID.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    if let Ok(mut guard) = PENDING_CIPHERS.lock() {
        guard.get_or_insert_with(HashMap::new).insert(req_id, tx);
    }

    emitter(YtmCipherRequest {
        req_id,
        js_url: player_js.js_url.clone(),
        base_js: if include_base_js {
            Some(player_js.base_js.clone())
        } else {
            None
        },
        alr_fn: player_js.alr_fn.clone(),
        raw_url: raw_url.to_string(),
        sp: sp.to_string(),
        s: s.to_string(),
    });

    match tokio::time::timeout(Duration::from_secs(12), rx).await {
        Ok(Ok(res)) => res,
        Ok(Err(_)) => Err(String::from("YTM cipher bridge channel closed")),
        Err(_) => {
            if let Ok(mut guard) = PENDING_CIPHERS.lock() {
                if let Some(map) = guard.as_mut() {
                    map.remove(&req_id);
                }
            }
            Err(String::from("YTM cipher bridge timed out"))
        }
    }
}

async fn fetch_ytm_player_js(client: &reqwest::Client) -> Result<CachedYtmPlayerJs, String> {
    if let Ok(guard) = YTM_PLAYER_JS_CACHE.lock() {
        if let Some(ref cached) = *guard {
            if cached.fetched_at.elapsed() < YTM_PLAYER_JS_TTL {
                return Ok(cached.clone());
            }
        }
    }

    let html = client
        .get("https://music.youtube.com/")
        .timeout(Duration::from_secs(10))
        .header("User-Agent", YTM_WEB_UA)
        .send()
        .await
        .map_err(|e| format!("Failed fetching music.youtube.com: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed reading music.youtube.com HTML: {e}"))?;

    let js_path = extract_player_js_path(&html)
        .ok_or_else(|| String::from("Could not locate player base.js URL in YTM HTML"))?;
    let js_url = if js_path.starts_with("http") {
        js_path
    } else {
        format!("https://music.youtube.com{js_path}")
    };

    let base_js = client
        .get(&js_url)
        .timeout(Duration::from_secs(14))
        .header("User-Agent", YTM_WEB_UA)
        .send()
        .await
        .map_err(|e| format!("Failed fetching player base.js: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed reading player base.js: {e}"))?;

    let (alr_fn, sts) = extract_alr_fn_and_sts(&base_js)
        .ok_or_else(|| String::from("Could not extract decipher helper or STS from base.js"))?;

    let entry = CachedYtmPlayerJs {
        js_url,
        sts,
        alr_fn,
        base_js,
        fetched_at: Instant::now(),
    };
    if let Ok(mut guard) = YTM_PLAYER_JS_CACHE.lock() {
        *guard = Some(entry.clone());
    }
    Ok(entry)
}

pub fn extract_player_js_path(html: &str) -> Option<String> {
    let marker = "/s/player/";
    let mut offset = 0;
    while let Some(pos) = html[offset..].find(marker) {
        let start = offset + pos;
        let rest = &html[start..];
        let end = rest
            .find(|c| c == '"' || c == '\'' || c == '\\')
            .unwrap_or(rest.len());
        let candidate = &rest[..end];
        if candidate.ends_with("base.js") {
            return Some(candidate.to_string());
        }
        offset = start + marker.len();
    }
    None
}

pub fn extract_alr_fn_and_sts(base_js: &str) -> Option<(String, u64)> {
    let sts_marker = "signatureTimestamp:";
    let sts_idx = base_js.find(sts_marker)? + sts_marker.len();
    let sts_digits: String = base_js[sts_idx..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let sts = sts_digits.parse::<u64>().ok()?;

    let alr_marker = ".set(\"alr\",\"yes\")";
    let mut search_from = 0;
    while let Some(rel) = base_js[search_from..].find(alr_marker) {
        let idx = search_from + rel;
        let window_start = idx.saturating_sub(140);
        let prefix = &base_js[window_start..idx];
        if let Some(fn_eq) = prefix.rfind("=function(") {
            let ident_rev: String = prefix[..fn_eq]
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$')
                .collect();
            if !ident_rev.is_empty() {
                let fn_name: String = ident_rev.chars().rev().collect();
                return Some((fn_name, sts));
            }
        }
        search_from = idx + alr_marker.len();
    }
    None
}

struct WebRemixCandidate {
    raw_url: String,
    sp: String,
    s: String,
    content_length: Option<u64>,
    bitrate_kbps: Option<u32>,
    loudness_db: Option<f32>,
    itag: Option<u64>,
}

/// Extracts relative track loudness (dB relative to YouTube's -14 LUFS reference) from InnerTube JSON.
pub fn extract_loudness_db(fmt: Option<&Value>, root: &Value) -> Option<f32> {
    fmt.and_then(|f| f.get("loudnessDb"))
        .or_else(|| root.pointer("/playerConfig/audioConfig/loudnessDb"))
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .filter(|v| v.is_finite() && (-40.0..=20.0).contains(v))
}

fn percent_decode_form(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(h), Some(l)) = (
                    (bytes[i + 1] as char).to_digit(16),
                    (bytes[i + 2] as char).to_digit(16),
                ) {
                    out.push(((h << 4) | l) as u8);
                    i += 3;
                    continue;
                }
                out.push(bytes[i]);
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_signature_cipher(cipher: &str) -> Option<(String, String, String)> {
    let mut url = None;
    let mut sp = String::from("sig");
    let mut s = None;
    for pair in cipher.split('&') {
        let mut it = pair.splitn(2, '=');
        let k = it.next()?;
        let v = it.next().unwrap_or("");
        match k {
            "url" => url = Some(percent_decode_form(v)),
            "sp" => {
                let decoded = percent_decode_form(v);
                if !decoded.is_empty() {
                    sp = decoded;
                }
            }
            "s" => s = Some(percent_decode_form(v)),
            _ => {}
        }
    }
    Some((url?, sp, s?))
}

fn pick_best_m4a_or_cipher(root: &Value) -> Option<WebRemixCandidate> {
    let formats = root.pointer("/streamingData/adaptiveFormats")?.as_array()?;
    formats
        .iter()
        .filter_map(|fmt| {
            let mime = fmt.get("mimeType")?.as_str()?;
            if !mime.starts_with("audio/mp4") {
                return None;
            }
            let (raw_url, sp, s) = if let Some(u) = fmt.get("url").and_then(|v| v.as_str()) {
                (u.to_string(), String::new(), String::new())
            } else {
                let cipher = fmt
                    .get("signatureCipher")
                    .or_else(|| fmt.get("cipher"))
                    .and_then(|v| v.as_str())?;
                parse_signature_cipher(cipher)?
            };
            let bitrate = fmt
                .get("bitrate")
                .or_else(|| fmt.get("averageBitrate"))
                .and_then(|b| b.as_u64())
                .unwrap_or(0);
            let bitrate_kbps = if bitrate > 0 {
                u32::try_from((bitrate + 500) / 1000).ok()
            } else {
                None
            };
            let content_length = fmt.get("contentLength").and_then(|v| {
                v.as_str()
                    .and_then(|st| st.parse::<u64>().ok())
                    .or_else(|| v.as_u64())
            });
            let itag = fmt.get("itag").and_then(|v| v.as_u64());
            let loudness_db = extract_loudness_db(Some(fmt), root);
            Some((
                bitrate,
                WebRemixCandidate {
                    raw_url,
                    sp,
                    s,
                    content_length,
                    bitrate_kbps,
                    loudness_db,
                    itag,
                },
            ))
        })
        .max_by_key(|(br, _)| *br)
        .map(|(_, cand)| cand)
}

async fn call_innertube_player(
    client: &reqwest::Client,
    video_id: &str,
    client_id: Option<&str>,
    client_ver: Option<&str>,
    user_agent: &str,
    visitor_data: &str,
    body: Value,
) -> Result<ResolvedStream, String> {
    let (resolved, _) = call_innertube_player_inner(
        client,
        INNERTUBE_PLAYER_URL,
        video_id,
        client_id,
        client_ver,
        user_agent,
        visitor_data,
        None,
        body,
    )
    .await?;
    Ok(resolved)
}

#[allow(clippy::too_many_arguments)]
async fn call_innertube_player_inner(
    client: &reqwest::Client,
    endpoint: &str,
    video_id: &str,
    client_id: Option<&str>,
    client_ver: Option<&str>,
    user_agent: &str,
    visitor_data: &str,
    ytm_auth: Option<&(String, String)>,
    body: Value,
) -> Result<(ResolvedStream, Option<u64>), String> {
    let mut req = client
        .post(endpoint)
        .timeout(Duration::from_secs(12))
        .header("User-Agent", user_agent)
        .json(&body);

    if let Some(id) = client_id {
        req = req.header("X-YouTube-Client-Name", id);
    }
    if let Some(ver) = client_ver {
        req = req.header("X-YouTube-Client-Version", ver);
    }
    if !visitor_data.is_empty() {
        req = req.header("X-Goog-Visitor-Id", visitor_data);
    }
    if let Some((cookie, sapisidhash)) = ytm_auth {
        req = req
            .header("Cookie", cookie)
            .header("Authorization", sapisidhash)
            .header("Origin", YTM_ORIGIN)
            .header("X-Origin", YTM_ORIGIN)
            .header("Referer", "https://music.youtube.com/")
            .header("X-Goog-AuthUser", "0");
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("InnerTube player request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("InnerTube player HTTP {}", resp.status()));
    }

    let root: Value = resp
        .json()
        .await
        .map_err(|e| format!("InnerTube player JSON parse failed: {e}"))?;

    let (url, content_length, bitrate_kbps, itag) = pick_best_m4a_detailed(&root).ok_or_else(|| {
        let reason = root
            .pointer("/playabilityStatus/reason")
            .and_then(|v| v.as_str())
            .unwrap_or("No direct audio/mp4 stream URL returned");
        reason.to_string()
    })?;

    let loudness_db = root
        .pointer("/streamingData/adaptiveFormats")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|f| f.get("itag").and_then(|i| i.as_u64()) == itag)
        })
        .and_then(|fmt| extract_loudness_db(Some(fmt), &root))
        .or_else(|| extract_loudness_db(None, &root));

    let mut headers = HashMap::new();
    headers.insert(String::from("User-Agent"), user_agent.to_string());

    Ok((
        ResolvedStream {
            url,
            ext: String::from("m4a"),
            content_length,
            bitrate_kbps,
            loudness_db,
            headers,
            video_id: video_id.to_string(),
        },
        itag,
    ))
}

/// Picks the highest-bitrate direct `audio/mp4` URL and optional contentLength from InnerTube `streamingData.adaptiveFormats`.
#[cfg(test)]
pub fn pick_best_m4a(root: &Value) -> Option<(String, Option<u64>)> {
    pick_best_m4a_detailed(root).map(|(url, len, _, _)| (url, len))
}

/// Detailed variant of [`pick_best_m4a`] returning `(url, content_length, bitrate_kbps, itag)`.
pub fn pick_best_m4a_detailed(
    root: &Value,
) -> Option<(String, Option<u64>, Option<u32>, Option<u64>)> {
    let formats = root.pointer("/streamingData/adaptiveFormats")?.as_array()?;

    formats
        .iter()
        .filter_map(|fmt| {
            let mime = fmt.get("mimeType")?.as_str()?;
            if !mime.starts_with("audio/mp4") {
                return None;
            }
            let url = fmt.get("url")?.as_str()?;
            let bitrate = fmt
                .get("bitrate")
                .or_else(|| fmt.get("averageBitrate"))
                .and_then(|b| b.as_u64())
                .unwrap_or(0);
            let bitrate_kbps = if bitrate > 0 {
                u32::try_from((bitrate + 500) / 1000).ok()
            } else {
                None
            };
            let content_length = fmt.get("contentLength").and_then(|v| {
                v.as_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .or_else(|| v.as_u64())
            });
            let itag = fmt.get("itag").and_then(|v| v.as_u64());
            Some((bitrate, url.to_string(), content_length, bitrate_kbps, itag))
        })
        .max_by_key(|(bitrate, _, _, _, _)| *bitrate)
        .map(|(_, url, len, kbps, itag)| (url, len, kbps, itag))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PipedStreamsResponse {
    audio_streams: Option<Vec<PipedAudioStream>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PipedAudioStream {
    url: Option<String>,
    mime_type: Option<String>,
    bitrate: Option<u64>,
    content_length: Option<u64>,
}

async fn extract_with_piped(
    client: &reqwest::Client,
    video_id: &str,
) -> Result<ResolvedStream, String> {
    for base in PIPED_INSTANCES {
        let endpoint = format!("{base}/streams/{video_id}");
        let Ok(resp) = client
            .get(&endpoint)
            .timeout(Duration::from_secs(6))
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(parsed) = resp.json::<PipedStreamsResponse>().await else {
            continue;
        };
        if let Some(streams) = parsed.audio_streams {
            let best_m4a = streams
                .into_iter()
                .filter(|s| {
                    s.mime_type
                        .as_deref()
                        .map(|m| m.contains("mp4"))
                        .unwrap_or(false)
                })
                .max_by_key(|s| s.bitrate.unwrap_or(0));

            if let Some(stream) = best_m4a {
                if let Some(url) = stream.url {
                    let bitrate_kbps = stream.bitrate.and_then(|b| {
                        if b == 0 {
                            None
                        } else if b >= 1000 {
                            u32::try_from((b + 500) / 1000).ok()
                        } else {
                            u32::try_from(b).ok()
                        }
                    });
                    return Ok(ResolvedStream {
                        url,
                        ext: String::from("m4a"),
                        content_length: stream.content_length,
                        bitrate_kbps,
                        loudness_db: None,
                        headers: HashMap::new(),
                        video_id: video_id.to_string(),
                    });
                }
            }
        }
    }
    Err(String::from("All Piped fallback instances failed"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_loudness_db_from_format_or_audio_config() {
        let root_fmt = json!({
            "playerConfig": { "audioConfig": { "loudnessDb": 1.2 } },
            "streamingData": { "adaptiveFormats": [{ "itag": 141, "loudnessDb": 3.5 }] }
        });
        let fmt = &root_fmt["streamingData"]["adaptiveFormats"][0];
        assert_eq!(extract_loudness_db(Some(fmt), &root_fmt), Some(3.5));

        let root_cfg = json!({
            "playerConfig": { "audioConfig": { "loudnessDb": -2.4 } }
        });
        assert_eq!(extract_loudness_db(None, &root_cfg), Some(-2.4));
    }

    #[test]
    fn extracts_alr_fn_sts_and_parses_signature_cipher() {
        let html = r#"<script src="/s/player/e03ac44d/player_es6.vflset/en_GB/base.js"></script>"#;
        assert_eq!(
            extract_player_js_path(html).as_deref(),
            Some("/s/player/e03ac44d/player_es6.vflset/en_GB/base.js")
        );

        let js = r#"foo=1;signatureTimestamp:20802;WG=function(a,b="",c=""){a=new g.oC(a,!0);a.set("alr","yes");return a};"#;
        assert_eq!(
            extract_alr_fn_and_sts(js),
            Some((String::from("WG"), 20802))
        );

        let cipher = "s=%3D%3DwvvwZ&sp=sig&url=https%3A%2F%2Fexample.com%2Fvideoplayback%3Fitag%3D141";
        assert_eq!(
            parse_signature_cipher(cipher),
            Some((
                String::from("https://example.com/videoplayback?itag=141"),
                String::from("sig"),
                String::from("==wvvwZ")
            ))
        );
    }

    #[test]
    fn extracts_visitor_data_token_from_sw_js() {
        let sample = r#")]}' [["some", "CgtyaV9kYWF0YTEyMzQ1Njc4OTA%3D"]]"#;
        assert_eq!(
            extract_visitor_data_token(sample).as_deref(),
            Some("CgtyaV9kYWF0YTEyMzQ1Njc4OTA%3D")
        );
    }

    #[test]
    fn picks_highest_bitrate_audio_mp4_url() {
        let sample = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 251,
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 160000,
                        "url": "https://cdn.example/opus"
                    },
                    {
                        "itag": 139,
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.5\"",
                        "bitrate": 48000,
                        "contentLength": "1013744",
                        "url": "https://cdn.example/low.m4a"
                    },
                    {
                        "itag": 140,
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 129500,
                        "contentLength": "2687663",
                        "url": "https://cdn.example/high.m4a"
                    }
                ]
            }
        });
        assert_eq!(
            pick_best_m4a(&sample),
            Some((
                String::from("https://cdn.example/high.m4a"),
                Some(2_687_663)
            ))
        );
    }

    #[test]
    fn picks_ytm_premium_256k_itag_141_over_140() {
        let sample = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 140,
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 129500,
                        "contentLength": "2687663",
                        "url": "https://cdn.example/standard.m4a"
                    },
                    {
                        "itag": 141,
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 256400,
                        "contentLength": "5312000",
                        "url": "https://cdn.example/premium256.m4a"
                    }
                ]
            }
        });
        assert_eq!(
            pick_best_m4a_detailed(&sample),
            Some((
                String::from("https://cdn.example/premium256.m4a"),
                Some(5_312_000),
                Some(256),
                Some(141)
            ))
        );
    }

    #[test]
    fn web_remix_cipher_picker_prefers_itag_141_over_140() {
        let sample = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 140,
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 129500,
                        "contentLength": "2687663",
                        "signatureCipher": "s=abc140&sp=sig&url=https%3A%2F%2Fcdn.example%2Fstd.m4a%3Fitag%3D140"
                    },
                    {
                        "itag": 141,
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 259100,
                        "contentLength": "5390000",
                        "signatureCipher": "s=abc141&sp=sig&url=https%3A%2F%2Fcdn.example%2Fprem.m4a%3Fitag%3D141"
                    }
                ]
            }
        });
        let picked = pick_best_m4a_or_cipher(&sample).expect("should pick itag 141 cipher candidate");
        assert_eq!(picked.itag, Some(141));
        assert_eq!(picked.bitrate_kbps, Some(259));
        assert_eq!(picked.content_length, Some(5_390_000));
        assert_eq!(picked.sp, "sig");
        assert_eq!(picked.s, "abc141");
    }
}
