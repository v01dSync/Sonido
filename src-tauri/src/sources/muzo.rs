use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{LyricLine, LyricWord, LyricsTrack, TrackInfo};
use crate::sources::accounts::{dpapi_protect, dpapi_unprotect};
use crate::sources::puller::ResolvedStream;

pub const MUZO_BASE_URL: &str = "https://data.kouzu.in";
const DEFAULT_CDN_NODES: &[&str] = &[
    "https://broken-sunset-356a.veltrix620.workers.dev",
    "https://calm-bread-1e03.muzom4andlossless.workers.dev",
    "https://odd-frog-5512.antig9469.workers.dev",
];
const DPAPI_MAGIC: &[u8] = b"MZDP1";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredMuzoConfig {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    api_key: Option<String>,
    #[serde(default = "default_true")]
    auto_add_missing: bool,
}

fn default_true() -> bool {
    true
}

impl Default for StoredMuzoConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            api_key: None,
            auto_add_missing: true,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct MuzoUsageState {
    used: u64,
    limit: u64,
    remaining: u64,
    total_streams: u64,
    last_checked_ms: Option<u64>,
    last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MuzoStatus {
    pub enabled: bool,
    pub has_key: bool,
    pub key_hint: Option<String>,
    pub auto_add_missing: bool,
    pub used: u64,
    pub limit: u64,
    pub remaining: u64,
    pub total_streams: u64,
    pub last_checked_ms: Option<u64>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MuzoStreamResp {
    #[serde(default, alias = "losslessUrl")]
    pub lossless_url: Option<String>,
    #[serde(default, alias = "m4aUrl", alias = "aacUrl")]
    pub m4a_url: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default, alias = "cdnBaseUrl")]
    pub cdn_base_url: Option<String>,
    #[serde(default, alias = "cdnInstances")]
    pub cdn_instances: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MuzoSyllable {
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default, alias = "atMs", alias = "startMs")]
    pub at_ms: Option<u64>,
    #[serde(default, alias = "durationMs")]
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MuzoLyricLine {
    #[serde(default, alias = "startTimeMs", alias = "startMs")]
    pub start_time_ms: Option<u64>,
    #[serde(default)]
    pub words: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub syllables: Vec<MuzoSyllable>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MuzoLyricsResp {
    #[serde(default)]
    pub synced: bool,
    #[serde(default, alias = "hasWordSync")]
    pub has_word_sync: bool,
    #[serde(default, alias = "hasSyllables")]
    pub has_syllables: bool,
    #[serde(default)]
    pub plain: Option<String>,
    #[serde(default)]
    pub lines: Vec<MuzoLyricLine>,
}

type StatusEmitter = Arc<dyn Fn(MuzoStatus) + Send + Sync>;
static STATUS_EMITTER: OnceLock<StatusEmitter> = OnceLock::new();
static GLOBAL_MUZO: OnceLock<Arc<MuzoManager>> = OnceLock::new();

pub fn register_muzo_status_emitter<F>(emitter: F)
where
    F: Fn(MuzoStatus) + Send + Sync + 'static,
{
    let _ = STATUS_EMITTER.set(Arc::new(emitter));
}

pub fn set_global_muzo(mgr: Arc<MuzoManager>) {
    let _ = GLOBAL_MUZO.set(mgr);
}

pub fn global_muzo() -> Option<Arc<MuzoManager>> {
    GLOBAL_MUZO.get().cloned()
}

fn emit_status(status: MuzoStatus) {
    if let Some(cb) = STATUS_EMITTER.get() {
        cb(status);
    }
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn mask_key_hint(key: &str) -> String {
    let trimmed = key.trim();
    if trimmed.len() <= 10 {
        return String::from("••••••");
    }
    let prefix = &trimmed[..trimmed.len().min(10)];
    let suffix = &trimmed[trimmed.len() - 4..];
    format!("{prefix}…{suffix}")
}

fn parse_header_u64(headers: &HeaderMap, name: &str) -> Option<u64> {
    let raw = headers.get(name)?.to_str().ok()?.trim();
    raw.parse::<f64>().ok().map(|v| v.max(0.0).floor() as u64)
}

fn extract_origin(url: &str) -> Option<String> {
    let rest_idx = url.find("://")? + 3;
    let slash_idx = url[rest_idx..].find('/').map(|i| rest_idx + i).unwrap_or(url.len());
    Some(url[..slash_idx].to_string())
}

fn build_stream_candidates(
    resp: &MuzoStreamResp,
    video_id: &str,
    aac_only: bool,
) -> Vec<(String, &'static str, Option<u32>)> {
    let mut nodes: Vec<String> = Vec::new();
    if let Some(ref b) = resp.cdn_base_url {
        let clean = b.trim().trim_end_matches('/');
        if !clean.is_empty() && !nodes.contains(&clean.to_string()) {
            nodes.push(clean.to_string());
        }
    }
    for n in &resp.cdn_instances {
        let clean = n.trim().trim_end_matches('/');
        if !clean.is_empty() && !nodes.contains(&clean.to_string()) {
            nodes.push(clean.to_string());
        }
    }
    for fallback in DEFAULT_CDN_NODES {
        let s = (*fallback).to_string();
        if !nodes.contains(&s) {
            nodes.push(s);
        }
    }

    let mut out: Vec<(String, &'static str, Option<u32>)> = Vec::new();
    let mut push_unique = |url: String, ext: &'static str, kbps: Option<u32>| {
        if !url.is_empty() && !out.iter().any(|(u, _, _)| u == &url) {
            out.push((url, ext, kbps));
        }
    };

    // 1. Lossless FLAC candidates first (skipped when user explicitly selects 320 kbps AAC)
    if !aac_only {
        let primary_flac = resp
            .lossless_url
            .as_deref()
            .or_else(|| {
                if resp.format.as_deref().map(|f| f.eq_ignore_ascii_case("flac")).unwrap_or(false) {
                    resp.url.as_deref()
                } else {
                    None
                }
            });
        if let Some(u) = primary_flac {
            push_unique(u.to_string(), "flac", None);
            if let Some(origin) = extract_origin(u) {
                let path = &u[origin.len()..];
                for node in &nodes {
                    push_unique(format!("{node}{path}"), "flac", None);
                }
            }
        }
        for node in &nodes {
            push_unique(
                format!("{node}/muzo/cdn/flac/lossless/{video_id}"),
                "flac",
                None,
            );
        }
    }

    // 2. 320 kbps AAC / M4A fallback candidates
    let primary_m4a = resp.m4a_url.as_deref().or_else(|| {
        let is_m4a = resp
            .format
            .as_deref()
            .is_some_and(|f| f.eq_ignore_ascii_case("m4a") || f.eq_ignore_ascii_case("aac"));
        if is_m4a {
            resp.url.as_deref()
        } else {
            None
        }
    });
    if let Some(u) = primary_m4a {
        push_unique(u.to_string(), "m4a", Some(320));
        if let Some(origin) = extract_origin(u) {
            let path = &u[origin.len()..];
            for node in &nodes {
                push_unique(format!("{node}{path}"), "m4a", Some(320));
            }
        }
    }
    for node in &nodes {
        push_unique(
            format!("{node}/muzo/cdn/m4a/stream/{video_id}"),
            "m4a",
            Some(320),
        );
    }

    out
}

fn parse_usage_json(root: &Value) -> (Option<u64>, Option<u64>, Option<u64>, Option<u64>) {
    let pick_u64 = |keys: &[&str]| -> Option<u64> {
        for k in keys {
            if let Some(v) = root.get(*k) {
                if let Some(n) = v.as_u64() {
                    return Some(n);
                }
                if let Some(f) = v.as_f64() {
                    return Some(f.max(0.0).floor() as u64);
                }
            }
        }
        None
    };

    let usage_obj = root.get("usage").unwrap_or(root);
    let pick_nested = |keys: &[&str]| -> Option<u64> {
        pick_u64(keys).or_else(|| {
            for k in keys {
                if let Some(v) = usage_obj.get(*k) {
                    if let Some(n) = v.as_u64() {
                        return Some(n);
                    }
                    if let Some(f) = v.as_f64() {
                        return Some(f.max(0.0).floor() as u64);
                    }
                }
            }
            None
        })
    };

    let used = pick_nested(&["used", "usageToday", "requestsToday", "usedToday"]);
    let limit = pick_nested(&["limit", "dailyLimit", "quota", "maxRequests"]);
    let remaining = pick_nested(&["remaining", "remainingToday", "creditsRemaining"])
        .or_else(|| match (limit, used) {
            (Some(l), Some(u)) => Some(l.saturating_sub(u)),
            _ => None,
        });
    let total_streams = pick_nested(&["totalStreams", "streams", "mediaStreams", "streamCount"]);
    (used, limit, remaining, total_streams)
}

pub fn parse_muzo_lyrics_resp(resp: &MuzoLyricsResp, track_id: &str) -> Option<LyricsTrack> {
    if !resp.lines.is_empty() {
        let mut lines: Vec<LyricLine> = Vec::with_capacity(resp.lines.len());
        let mut any_syllable = false;

        for (idx, item) in resp.lines.iter().enumerate() {
            let mut words: Vec<LyricWord> = Vec::new();
            for syl in &item.syllables {
                let Some(start) = syl.at_ms else {
                    continue;
                };
                let text = syl.text.as_deref().unwrap_or("").trim();
                if text.is_empty() {
                    continue;
                }
                let dur = syl.duration_ms.unwrap_or(200).max(50);
                words.push(LyricWord {
                    text: text.to_string(),
                    romanized: None,
                    start_ms: start,
                    end_ms: start.saturating_add(dur),
                });
            }

            let raw_text = item
                .words
                .as_deref()
                .or(item.text.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    words
                        .iter()
                        .map(|w| w.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                });
            if raw_text.is_empty() {
                continue;
            }

            let start_ms = item
                .start_time_ms
                .or_else(|| words.first().map(|w| w.start_ms))
                .unwrap_or(0);
            let next_start = resp
                .lines
                .get(idx + 1)
                .and_then(|n| n.start_time_ms.or_else(|| n.syllables.first().and_then(|s| s.at_ms)));
            let end_ms = words
                .last()
                .map(|w| w.end_ms)
                .or_else(|| next_start.filter(|&ns| ns > start_ms))
                .unwrap_or(start_ms + 3_500)
                .max(start_ms + 200);

            let line_is_word = !words.is_empty();
            if line_is_word {
                any_syllable = true;
            }

            lines.push(LyricLine {
                start_ms,
                end_ms,
                text: raw_text,
                romanized: None,
                words,
                is_word_synced: line_is_word,
            });
        }

        if !lines.is_empty() {
            lines.sort_by_key(|l| l.start_ms);
            let (sync_mode, source) = if any_syllable || resp.has_syllables || resp.has_word_sync {
                ("word", "Muzo (Syllable Sync)")
            } else if resp.synced || lines.iter().any(|l| l.start_ms > 0) {
                ("line", "Muzo (Line Sync)")
            } else {
                ("plain", "Muzo (Plain)")
            };
            return Some(LyricsTrack {
                track_id: track_id.to_string(),
                sync_mode: sync_mode.to_string(),
                source: source.to_string(),
                lines,
            });
        }
    }

    if let Some(ref plain) = resp.plain {
        let lines: Vec<LyricLine> = plain
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| LyricLine {
                start_ms: 0,
                end_ms: 0,
                text: l.to_string(),
                romanized: None,
                words: Vec::new(),
                is_word_synced: false,
            })
            .collect();
        if !lines.is_empty() {
            return Some(LyricsTrack {
                track_id: track_id.to_string(),
                sync_mode: String::from("plain"),
                source: String::from("Muzo (Plain)"),
                lines,
            });
        }
    }

    None
}

pub struct MuzoManager {
    config_path: PathBuf,
    config: Mutex<StoredMuzoConfig>,
    usage: Mutex<MuzoUsageState>,
}

impl MuzoManager {
    pub fn new(config_path: PathBuf) -> Self {
        let config = Self::load_config(&config_path);
        Self {
            config_path,
            config: Mutex::new(config),
            usage: Mutex::new(MuzoUsageState::default()),
        }
    }

    fn load_config(path: &PathBuf) -> StoredMuzoConfig {
        let Ok(bytes) = fs::read(path) else {
            return StoredMuzoConfig::default();
        };
        let plain = if bytes.starts_with(DPAPI_MAGIC) {
            match dpapi_unprotect(&bytes[DPAPI_MAGIC.len()..]) {
                Some(dec) => dec,
                None => return StoredMuzoConfig::default(),
            }
        } else {
            bytes
        };
        serde_json::from_slice::<StoredMuzoConfig>(&plain).unwrap_or_default()
    }

    fn save_config(&self, cfg: &StoredMuzoConfig) {
        if let Some(parent) = self.config_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let Ok(json) = serde_json::to_vec(cfg) else {
            return;
        };
        let payload = if let Some(enc) = dpapi_protect(&json) {
            let mut out = Vec::with_capacity(DPAPI_MAGIC.len() + enc.len());
            out.extend_from_slice(DPAPI_MAGIC);
            out.extend_from_slice(&enc);
            out
        } else {
            json
        };
        let tmp = self.config_path.with_extension("tmp");
        if fs::write(&tmp, payload).is_ok() {
            let _ = fs::rename(&tmp, &self.config_path);
        }
    }

    pub fn status(&self) -> MuzoStatus {
        let cfg = self.config.lock().map(|g| g.clone()).unwrap_or_default();
        let usage = self.usage.lock().map(|g| g.clone()).unwrap_or_default();
        let key_opt = cfg.api_key.as_deref().map(str::trim).filter(|k| !k.is_empty());
        MuzoStatus {
            enabled: cfg.enabled,
            has_key: key_opt.is_some(),
            key_hint: key_opt.map(mask_key_hint),
            auto_add_missing: cfg.auto_add_missing,
            used: usage.used,
            limit: usage.limit,
            remaining: usage.remaining,
            total_streams: usage.total_streams,
            last_checked_ms: usage.last_checked_ms,
            last_error: usage.last_error,
        }
    }

    pub fn can_use_api(&self) -> bool {
        let cfg = self.config.lock().map(|g| g.clone()).unwrap_or_default();
        let has_key = cfg
            .api_key
            .as_deref()
            .map(str::trim)
            .is_some_and(|k| !k.is_empty());
        if !cfg.enabled || !has_key {
            return false;
        }
        let usage = self.usage.lock().map(|g| g.clone()).unwrap_or_default();
        // If usage has never been fetched yet (limit == 0), allow the attempt so headers populate it
        usage.limit == 0 || usage.remaining > 0
    }

    fn api_key(&self) -> Option<String> {
        self.config
            .lock()
            .ok()?
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_string)
    }

    pub fn set_config(
        &self,
        enabled: Option<bool>,
        api_key: Option<String>,
        auto_add_missing: Option<bool>,
    ) -> MuzoStatus {
        if let Ok(mut guard) = self.config.lock() {
            if let Some(en) = enabled {
                guard.enabled = en;
            }
            if let Some(k) = api_key {
                let clean = k.trim().to_string();
                guard.api_key = if clean.is_empty() { None } else { Some(clean) };
            }
            if let Some(auto_add) = auto_add_missing {
                guard.auto_add_missing = auto_add;
            }
            self.save_config(&guard);
        }
        if let Ok(mut ug) = self.usage.lock() {
            ug.last_error = None;
        }
        let st = self.status();
        emit_status(st.clone());
        st
    }

    pub fn clear_key(&self) -> MuzoStatus {
        if let Ok(mut guard) = self.config.lock() {
            guard.api_key = None;
            guard.enabled = false;
            self.save_config(&guard);
        }
        if let Ok(mut ug) = self.usage.lock() {
            *ug = MuzoUsageState::default();
        }
        let st = self.status();
        emit_status(st.clone());
        st
    }

    fn update_usage_from_headers(&self, headers: &HeaderMap) {
        let limit = parse_header_u64(headers, "x-ratelimit-limit");
        let remaining = parse_header_u64(headers, "x-ratelimit-remaining");
        let used = parse_header_u64(headers, "x-ratelimit-used");
        if limit.is_none() && remaining.is_none() && used.is_none() {
            return;
        }
        if let Ok(mut ug) = self.usage.lock() {
            if let Some(l) = limit {
                ug.limit = l;
            }
            if let Some(u) = used {
                ug.used = u;
            }
            if let Some(r) = remaining {
                ug.remaining = r;
            } else if let (Some(l), Some(u)) = (limit, used) {
                ug.remaining = l.saturating_sub(u);
            }
            ug.last_checked_ms = Some(now_epoch_ms());
            if ug.remaining > 0 {
                ug.last_error = None;
            }
        }
        emit_status(self.status());
    }

    fn mark_rate_limited(&self) {
        if let Ok(mut ug) = self.usage.lock() {
            ug.remaining = 0;
            ug.last_checked_ms = Some(now_epoch_ms());
            ug.last_error = Some(String::from("Daily quota reached (resets 00:00 UTC)"));
        }
        emit_status(self.status());
    }

    fn set_error(&self, msg: String) {
        if let Ok(mut ug) = self.usage.lock() {
            ug.last_error = Some(msg);
        }
        emit_status(self.status());
    }

    pub async fn refresh_usage(&self, client: &reqwest::Client) -> MuzoStatus {
        let Some(key) = self.api_key() else {
            return self.status();
        };
        let url = format!("{MUZO_BASE_URL}/api/v1/user/usage");
        match client
            .get(&url)
            .timeout(Duration::from_secs(10))
            .header("X-API-Key", &key)
            .send()
            .await
        {
            Ok(resp) => {
                self.update_usage_from_headers(resp.headers());
                let status_code = resp.status();
                if status_code.is_success() {
                    if let Ok(val) = resp.json::<Value>().await {
                        let (used, limit, remaining, streams) = parse_usage_json(&val);
                        if let Ok(mut ug) = self.usage.lock() {
                            if let Some(u) = used {
                                ug.used = u;
                            }
                            if let Some(l) = limit {
                                ug.limit = l;
                            }
                            if let Some(r) = remaining {
                                ug.remaining = r;
                            }
                            if let Some(s) = streams {
                                ug.total_streams = s;
                            }
                            ug.last_checked_ms = Some(now_epoch_ms());
                            ug.last_error = None;
                        }
                    }
                } else if status_code.as_u16() == 401 {
                    self.set_error(String::from("Invalid API key (401)"));
                } else {
                    self.set_error(format!("Usage check returned HTTP {status_code}"));
                }
            }
            Err(e) => {
                self.set_error(format!("Usage check failed: {e}"));
            }
        }
        let st = self.status();
        emit_status(st.clone());
        st
    }

    async fn queue_missing_track(client: &reqwest::Client, video_id: &str) {
        let url = format!("{MUZO_BASE_URL}/api/v1/stream/add");
        let _ = client
            .get(&url)
            .timeout(Duration::from_secs(6))
            .query(&[("id", video_id)])
            .send()
            .await;
    }

    async fn probe_stream_candidate(
        client: &reqwest::Client,
        url: &str,
        ext: &str,
        api_key: &str,
    ) -> Option<(Option<u64>, HashMap<String, String>)> {
        for include_auth in [false, true] {
            let mut req = client
                .get(url)
                .timeout(Duration::from_secs(6))
                .header("Range", "bytes=0-63");
            if include_auth {
                req = req.header("Authorization", format!("Bearer {api_key}"));
            }
            let Ok(resp) = req.send().await else {
                continue;
            };
            let code = resp.status().as_u16();
            if code == 401 || code == 403 {
                if !include_auth {
                    continue;
                }
                return None;
            }
            if !resp.status().is_success() {
                return None;
            }
            let content_len = resp
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.rsplit('/').next())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .or_else(|| {
                    if code == 200 {
                        resp.content_length()
                    } else {
                        None
                    }
                });
            let Ok(bytes) = resp.bytes().await else {
                return None;
            };
            let valid = if ext == "flac" {
                bytes.len() >= 4 && &bytes[..4] == b"fLaC"
            } else {
                bytes.len() >= 12 && (&bytes[4..8] == b"ftyp" || bytes.len() >= 32)
            };
            if valid {
                let mut hdrs = HashMap::new();
                if include_auth {
                    hdrs.insert(String::from("Authorization"), format!("Bearer {api_key}"));
                }
                return Some((content_len, hdrs));
            }
        }
        None
    }

    pub async fn resolve_stream(
        &self,
        client: &reqwest::Client,
        video_id: &str,
        aac_only: bool,
    ) -> Option<ResolvedStream> {
        if !self.can_use_api() || video_id.trim().len() < 8 {
            return None;
        }
        let key = self.api_key()?;
        let auto_add = self.config.lock().ok().is_some_and(|c| c.auto_add_missing);

        // Use dedicated endpoints so provider analytics count FLAC vs AAC accurately
        // without ever spending more than 1 credit per track.
        let endpoint = if aac_only {
            format!("{MUZO_BASE_URL}/api/v1/stream/aac")
        } else {
            format!("{MUZO_BASE_URL}/api/v1/stream/lossless")
        };
        let resp = client
            .get(&endpoint)
            .timeout(Duration::from_secs(8))
            .header("X-API-Key", &key)
            .query(&[("id", video_id)])
            .send()
            .await
            .ok()?;

        self.update_usage_from_headers(resp.headers());
        let code = resp.status().as_u16();
        if code == 429 {
            self.mark_rate_limited();
            return None;
        }
        if code == 401 {
            self.set_error(String::from("Invalid API key (401)"));
            return None;
        }
        if code == 404 {
            if auto_add {
                let c = client.clone();
                let vid = video_id.to_string();
                tauri::async_runtime::spawn(async move {
                    Self::queue_missing_track(&c, &vid).await;
                });
            }
            return None;
        }
        if !resp.status().is_success() {
            return None;
        }

        let parsed = resp.json::<MuzoStreamResp>().await.ok()?;
        let candidates = build_stream_candidates(&parsed, video_id, aac_only);
        for (cand_url, ext, bitrate_kbps) in candidates {
            if let Some((content_len, headers)) =
                Self::probe_stream_candidate(client, &cand_url, ext, &key).await
            {
                return Some(ResolvedStream {
                    video_id: video_id.to_string(),
                    url: cand_url,
                    ext: ext.to_string(),
                    content_length: content_len,
                    headers,
                    bitrate_kbps,
                    loudness_db: None,
                });
            }
        }

        if auto_add {
            let c = client.clone();
            let vid = video_id.to_string();
            tauri::async_runtime::spawn(async move {
                Self::queue_missing_track(&c, &vid).await;
            });
        }
        None
    }

    pub async fn fetch_lyrics(
        &self,
        client: &reqwest::Client,
        track: &TrackInfo,
    ) -> Option<LyricsTrack> {
        if !self.can_use_api() {
            return None;
        }
        let video_id = track.source_id.as_deref().filter(|s| s.trim().len() == 11)?;
        let key = self.api_key()?;
        let mut params = vec![("id", video_id.to_string())];
        if !track.title.trim().is_empty() {
            params.push(("name", track.title.trim().to_string()));
        }
        if !track.artist.trim().is_empty() {
            params.push(("artist", track.artist.trim().to_string()));
        }
        if track.duration_ms > 5_000 {
            params.push(("duration", (track.duration_ms / 1000).to_string()));
        }

        let url = format!("{MUZO_BASE_URL}/api/v1/lyrics");
        let resp = client
            .get(&url)
            .timeout(Duration::from_secs(8))
            .header("X-API-Key", &key)
            .query(&params)
            .send()
            .await
            .ok()?;

        self.update_usage_from_headers(resp.headers());
        let code = resp.status().as_u16();
        if code == 429 {
            self.mark_rate_limited();
            return None;
        }
        if code == 401 {
            self.set_error(String::from("Invalid API key (401)"));
            return None;
        }
        if !resp.status().is_success() {
            return None;
        }
        let payload = resp.json::<MuzoLyricsResp>().await.ok()?;
        parse_muzo_lyrics_resp(&payload, &track.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_flac_then_aac_candidates_with_cdn_failover() {
        let resp = MuzoStreamResp {
            lossless_url: Some(String::from("https://edge1.example/muzo/cdn/flac/lossless/R-hYM3BqTbA")),
            m4a_url: Some(String::from("https://edge1.example/muzo/cdn/m4a/stream/R-hYM3BqTbA")),
            url: None,
            format: Some(String::from("flac")),
            cdn_base_url: Some(String::from("https://edge1.example")),
            cdn_instances: vec![String::from("https://edge2.example")],
        };
        let cands = build_stream_candidates(&resp, "R-hYM3BqTbA", false);
        assert_eq!(cands[0].1, "flac");
        assert!(cands[0].2.is_none());
        assert!(cands.iter().any(|(u, ext, _)| u.contains("edge2.example") && *ext == "flac"));
        let first_m4a = cands.iter().position(|(_, ext, _)| *ext == "m4a").unwrap();
        let last_flac = cands.iter().rposition(|(_, ext, _)| *ext == "flac").unwrap();
        assert!(last_flac < first_m4a, "all FLAC candidates must precede M4A fallback");
        assert_eq!(cands[first_m4a].2, Some(320));

        // 320 kbps AAC-only mode omits FLAC candidates
        let aac_cands = build_stream_candidates(&resp, "R-hYM3BqTbA", true);
        assert!(aac_cands.iter().all(|(_, ext, _)| *ext == "m4a"));
        assert_eq!(aac_cands[0].2, Some(320));
    }

    #[test]
    fn parses_muzo_syllable_lyrics_into_word_sync() {
        let resp = MuzoLyricsResp {
            synced: true,
            has_word_sync: true,
            has_syllables: true,
            plain: None,
            lines: vec![MuzoLyricLine {
                start_time_ms: Some(14200),
                words: Some(String::from("Look into the mirror")),
                text: None,
                syllables: vec![
                    MuzoSyllable { text: Some(String::from("Look")), at_ms: Some(14200), duration_ms: Some(310) },
                    MuzoSyllable { text: Some(String::from("into")), at_ms: Some(14550), duration_ms: Some(340) },
                ],
            }],
        };
        let parsed = parse_muzo_lyrics_resp(&resp, "t1").expect("should parse syllable lyrics");
        assert_eq!(parsed.sync_mode, "word");
        assert_eq!(parsed.source, "Muzo (Syllable Sync)");
        assert_eq!(parsed.lines[0].words.len(), 2);
        assert_eq!(parsed.lines[0].words[0].end_ms, 14510);
    }

    #[test]
    fn parses_usage_json_and_masks_key_hint() {
        let val: Value = serde_json::json!({
            "used": 12,
            "limit": 100,
            "totalStreams": 45
        });
        assert_eq!(parse_usage_json(&val), (Some(12), Some(100), Some(88), Some(45)));
        assert_eq!(
            mask_key_hint("muzo_live_5b1294f293a79085075071e0489361251435d8c55f4cd3c4"),
            "muzo_live_…d3c4"
        );
    }
}
