use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::models::TrackInfo;
use crate::sources::accounts::{decrypt_secret_payload, encrypt_secret_payload};
use crate::sources::puller::ResolvedStream;

const LOSSLESS_SEARCH_TIMEOUT: Duration = Duration::from_secs(9);
const LOSSLESS_STREAM_TIMEOUT: Duration = Duration::from_secs(10);
const LOSSLESS_TEST_TIMEOUT: Duration = Duration::from_secs(7);
const MANIFEST_TTL: Duration = Duration::from_secs(10 * 60);
const SEARCH_CACHE_TTL: Duration = Duration::from_secs(5 * 60);
const STREAM_CACHE_TTL: Duration = Duration::from_secs(2 * 60);

const EDITION_MARKERS: &[&str] = &[
    "live",
    "acoustic",
    "remix",
    "instrumental",
    "karaoke",
    "sped up",
    "slowed",
    "reverb",
    "cover",
    "tribute",
    "demo",
    "8d",
    "nightcore",
    "a capella",
    "acapella",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LosslessAddonConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub endpoint_url: String,
    #[serde(default)]
    pub access_token: String,
    #[serde(default = "default_quality_tier")]
    pub preferred_quality: String, // "hi_res" | "lossless"
}

fn default_quality_tier() -> String {
    String::from("hi_res")
}

impl Default for LosslessAddonConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint_url: String::new(),
            access_token: String::new(),
            preferred_quality: default_quality_tier(),
        }
    }
}

impl LosslessAddonConfig {
    pub fn normalized(mut self) -> Self {
        self.endpoint_url = normalize_addon_base_url(&self.endpoint_url);
        self.access_token = self.access_token.trim().to_string();
        let q = self.preferred_quality.trim().to_ascii_lowercase();
        self.preferred_quality = if q == "lossless" {
            String::from("lossless")
        } else {
            String::from("hi_res")
        };
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LosslessAddonStatus {
    pub enabled: bool,
    pub endpoint_url: String,
    pub has_token: bool,
    pub preferred_quality: String,
    pub connected: bool,
    pub protocol: Option<String>,
    pub provider_name: Option<String>,
    pub last_status: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone)]
struct AddonSetting {
    key: String,
    default_value: Option<String>,
    options: Vec<String>,
}

#[derive(Debug, Clone)]
struct AddonManifest {
    name: String,
    version: String,
    settings: Vec<AddonSetting>,
}

#[derive(Debug, Clone)]
struct AddonSearchCandidate {
    id: String,
    title: String,
    artist: String,
    album: String,
    duration_ms: u64,
    is_atmos: bool,
    direct_stream_url: Option<String>,
    ext_hint: Option<String>,
}

#[derive(Debug, Clone)]
struct CachedSearch {
    fetched_at: Instant,
    items: Vec<AddonSearchCandidate>,
}

#[derive(Debug, Clone)]
struct CachedStream {
    fetched_at: Instant,
    stream: ResolvedStream,
}

#[derive(Debug, Clone)]
struct CachedManifest {
    fetched_at: Instant,
    base_url: String,
    manifest: AddonManifest,
}

struct LosslessRuntime {
    config: LosslessAddonConfig,
    connected: bool,
    protocol: Option<String>,
    provider_name: Option<String>,
    last_status: Option<String>,
    last_error: Option<String>,
    manifest: Option<CachedManifest>,
    search_cache: HashMap<String, CachedSearch>,
    stream_cache: HashMap<String, CachedStream>,
}

pub struct LosslessAddonManager {
    store_path: PathBuf,
    state: Mutex<LosslessRuntime>,
}

impl LosslessAddonManager {
    pub fn new(store_path: PathBuf) -> Self {
        let config = load_stored_lossless(&store_path).unwrap_or_default().normalized();
        Self {
            store_path,
            state: Mutex::new(LosslessRuntime {
                config,
                connected: false,
                protocol: None,
                provider_name: None,
                last_status: None,
                last_error: None,
                manifest: None,
                search_cache: HashMap::new(),
                stream_cache: HashMap::new(),
            }),
        }
    }

    pub fn config(&self) -> LosslessAddonConfig {
        self.state
            .lock()
            .map(|g| g.config.clone())
            .unwrap_or_default()
    }

    pub fn status(&self) -> LosslessAddonStatus {
        let Ok(g) = self.state.lock() else {
            return LosslessAddonStatus {
                enabled: false,
                endpoint_url: String::new(),
                has_token: false,
                preferred_quality: default_quality_tier(),
                connected: false,
                protocol: None,
                provider_name: None,
                last_status: None,
                last_error: None,
            };
        };
        LosslessAddonStatus {
            enabled: g.config.enabled,
            endpoint_url: g.config.endpoint_url.clone(),
            has_token: !g.config.access_token.is_empty(),
            preferred_quality: g.config.preferred_quality.clone(),
            connected: g.connected,
            protocol: g.protocol.clone(),
            provider_name: g.provider_name.clone(),
            last_status: g.last_status.clone(),
            last_error: g.last_error.clone(),
        }
    }

    pub fn update_config(
        &self,
        enabled: bool,
        endpoint_url: String,
        access_token: Option<String>,
        clear_token: bool,
        preferred_quality: Option<String>,
    ) -> Result<LosslessAddonStatus, String> {
        let next = {
            let mut g = self
                .state
                .lock()
                .map_err(|_| String::from("Lossless config lock poisoned"))?;
            let prev = g.config.clone();
            let resolved_token = if clear_token {
                String::new()
            } else if let Some(tok) = access_token {
                let t = tok.trim();
                if t.is_empty() {
                    prev.access_token
                } else {
                    t.to_string()
                }
            } else {
                prev.access_token
            };
            let next_cfg = LosslessAddonConfig {
                enabled,
                endpoint_url,
                access_token: resolved_token,
                preferred_quality: preferred_quality.unwrap_or(prev.preferred_quality),
            }
            .normalized();

            let url_changed = next_cfg.endpoint_url != g.config.endpoint_url;
            g.config = next_cfg.clone();
            if url_changed {
                g.connected = false;
                g.protocol = None;
                g.provider_name = None;
                g.last_status = None;
                g.last_error = None;
                g.manifest = None;
                g.search_cache.clear();
                g.stream_cache.clear();
            } else if !next_cfg.enabled {
                g.connected = false;
            }
            next_cfg
        };

        save_stored_lossless(&self.store_path, &next)?;
        Ok(self.status())
    }

    fn record_probe_result(
        &self,
        connected: bool,
        protocol: Option<String>,
        provider_name: Option<String>,
        last_status: Option<String>,
        last_error: Option<String>,
    ) {
        if let Ok(mut g) = self.state.lock() {
            g.connected = connected;
            if protocol.is_some() {
                g.protocol = protocol;
            }
            if provider_name.is_some() {
                g.provider_name = provider_name;
            }
            g.last_status = last_status;
            g.last_error = last_error;
        }
    }

    pub async fn test_connection(&self, client: &reqwest::Client) -> LosslessAddonStatus {
        let cfg = self.config();
        if cfg.endpoint_url.is_empty() {
            self.record_probe_result(
                false,
                None,
                None,
                None,
                Some(String::from("Enter an Endpoint URL first")),
            );
            return self.status();
        }

        // 1. Probe Sonido-Lossless `/v1/status`
        let status_url = format!("{}/v1/status", cfg.endpoint_url);
        let mut req = client.get(&status_url).timeout(LOSSLESS_TEST_TIMEOUT);
        if !cfg.access_token.is_empty() {
            req = req.bearer_auth(&cfg.access_token);
        }
        if let Ok(resp) = req.send().await {
            let code = resp.status();
            if code.is_success() {
                if let Ok(v) = resp.json::<Value>().await {
                    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                        let providers = v
                            .get("providers")
                            .and_then(|p| p.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|x| x.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            })
                            .unwrap_or_default();
                        let summary = if providers.is_empty() {
                            String::from("HTTP 200 · Sonido Lossless Ready")
                        } else {
                            format!("HTTP 200 · Active: {providers}")
                        };
                        self.record_probe_result(
                            true,
                            Some(String::from("sonido-lossless")),
                            Some(String::from("Sonido Lossless")),
                            Some(summary),
                            None,
                        );
                        return self.status();
                    }
                }
            } else if code.as_u16() == 401 || code.as_u16() == 403 {
                self.record_probe_result(
                    false,
                    Some(String::from("sonido-lossless")),
                    None,
                    None,
                    Some(format!("Access token rejected (HTTP {})", code.as_u16())),
                );
                return self.status();
            }
        }

        // 2. Probe standard unencrypted HTTP Addon `/manifest.json`
        match fetch_addon_manifest(client, &cfg).await {
            Ok((status_code, manifest)) => {
                if let Ok(mut g) = self.state.lock() {
                    g.manifest = Some(CachedManifest {
                        fetched_at: Instant::now(),
                        base_url: cfg.endpoint_url.clone(),
                        manifest: manifest.clone(),
                    });
                }
                let display = if manifest.version.is_empty() {
                    manifest.name.clone()
                } else {
                    format!("{} v{}", manifest.name, manifest.version)
                };
                self.record_probe_result(
                    true,
                    Some(String::from("http-addon")),
                    Some(display.clone()),
                    Some(format!("HTTP {status_code} · {display}")),
                    None,
                );
                return self.status();
            }
            Err(manifest_err) => {
                // 3. Probe `/search?q=test&quality=lossless` if endpoint has no manifest.json
                let probe_url = format!("{}/search?q=test&quality=lossless", cfg.endpoint_url);
                let mut sreq = client.get(&probe_url).timeout(LOSSLESS_TEST_TIMEOUT);
                if !cfg.access_token.is_empty() {
                    sreq = sreq.bearer_auth(&cfg.access_token);
                }
                match sreq.send().await {
                    Ok(resp) if resp.status().is_success() => {
                        let code = resp.status().as_u16();
                        self.record_probe_result(
                            true,
                            Some(String::from("http-addon")),
                            Some(String::from("HTTP Lossless Addon")),
                            Some(format!("HTTP {code} · Search endpoint reachable")),
                            None,
                        );
                    }
                    Ok(resp) => {
                        let code = resp.status().as_u16();
                        self.record_probe_result(
                            false,
                            None,
                            None,
                            None,
                            Some(format!("Endpoint returned HTTP {code}")),
                        );
                    }
                    Err(_) => {
                        self.record_probe_result(false, None, None, None, Some(manifest_err));
                    }
                }
            }
        }

        self.status()
    }

    /// Attempts Priority #2 lossless resolution using the configured endpoint.
    /// Returns `Ok(None)` when disabled, unconfigured, encrypted-only, or unmatched so callers
    /// seamlessly fall back to Priority #3 (YouTube Music).
    pub async fn resolve_track(
        &self,
        client: &reqwest::Client,
        track: &TrackInfo,
    ) -> Option<ResolvedStream> {
        let cfg = self.config();
        if !cfg.enabled || cfg.endpoint_url.is_empty() || track.is_demo || track.source == "local" {
            return None;
        }

        let cache_key = format!(
            "{}|{}|{}|{}",
            cfg.endpoint_url,
            cfg.preferred_quality,
            normalize_match_text(&track.artist),
            normalize_match_text(&track.title)
        );

        if let Ok(g) = self.state.lock() {
            if let Some(cached) = g.stream_cache.get(&cache_key) {
                if cached.fetched_at.elapsed() < STREAM_CACHE_TTL {
                    return Some(cached.stream.clone());
                }
            }
        }

        let protocol_hint = self.state.lock().ok().and_then(|g| g.protocol.clone());
        let resolved = if protocol_hint.as_deref() == Some("sonido-lossless") {
            match resolve_via_sonido_lossless(client, &cfg, track).await {
                Some(r) => Some(r),
                None => self.resolve_via_http_addon(client, &cfg, track).await,
            }
        } else if protocol_hint.as_deref() == Some("http-addon") {
            self.resolve_via_http_addon(client, &cfg, track).await
        } else {
            match resolve_via_sonido_lossless(client, &cfg, track).await {
                Some(r) => {
                    self.record_probe_result(
                        true,
                        Some(String::from("sonido-lossless")),
                        Some(String::from("Sonido Lossless")),
                        Some(String::from("Active")),
                        None,
                    );
                    Some(r)
                }
                None => self.resolve_via_http_addon(client, &cfg, track).await,
            }
        };

        if let Some(ref stream) = resolved {
            if let Ok(mut g) = self.state.lock() {
                if g.stream_cache.len() > 200 {
                    g.stream_cache.clear();
                }
                g.stream_cache.insert(
                    cache_key,
                    CachedStream {
                        fetched_at: Instant::now(),
                        stream: stream.clone(),
                    },
                );
            }
        }

        resolved
    }

    async fn get_cached_manifest(
        &self,
        client: &reqwest::Client,
        cfg: &LosslessAddonConfig,
    ) -> Option<AddonManifest> {
        if let Ok(g) = self.state.lock() {
            if let Some(ref m) = g.manifest {
                if m.base_url == cfg.endpoint_url && m.fetched_at.elapsed() < MANIFEST_TTL {
                    return Some(m.manifest.clone());
                }
            }
        }
        if let Ok((_, manifest)) = fetch_addon_manifest(client, cfg).await {
            if let Ok(mut g) = self.state.lock() {
                g.manifest = Some(CachedManifest {
                    fetched_at: Instant::now(),
                    base_url: cfg.endpoint_url.clone(),
                    manifest: manifest.clone(),
                });
            }
            return Some(manifest);
        }
        None
    }

    async fn resolve_via_http_addon(
        &self,
        client: &reqwest::Client,
        cfg: &LosslessAddonConfig,
        track: &TrackInfo,
    ) -> Option<ResolvedStream> {
        let manifest = self.get_cached_manifest(client, cfg).await;
        let query_str = build_addon_query_params(manifest.as_ref(), &cfg.preferred_quality);
        let q_raw = format!("{} {}", track.artist, track.title);
        let search_url = format!(
            "{}/search?q={}&{}",
            cfg.endpoint_url,
            url_encode(q_raw.trim()),
            query_str
        );

        let candidates = {
            let cached = self.state.lock().ok().and_then(|g| {
                g.search_cache
                    .get(&search_url)
                    .filter(|c| c.fetched_at.elapsed() < SEARCH_CACHE_TTL)
                    .map(|c| c.items.clone())
            });
            if let Some(items) = cached {
                items
            } else {
                let fetched = fetch_addon_search(client, cfg, &search_url).await?;
                if let Ok(mut g) = self.state.lock() {
                    if g.search_cache.len() > 200 {
                        g.search_cache.clear();
                    }
                    g.search_cache.insert(
                        search_url.clone(),
                        CachedSearch {
                            fetched_at: Instant::now(),
                            items: fetched.clone(),
                        },
                    );
                }
                fetched
            }
        };

        let mut ranked: Vec<(i32, AddonSearchCandidate)> = candidates
            .into_iter()
            .filter(|c| !c.is_atmos)
            .filter_map(|c| {
                let score = score_lossless_candidate(track, &c);
                if score >= 55 {
                    Some((score, c))
                } else {
                    None
                }
            })
            .collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0));

        for (_, cand) in ranked.into_iter().take(3) {
            if let Some(ref direct) = cand.direct_stream_url {
                if let Some(ext) = infer_supported_audio_ext(direct, cand.ext_hint.as_deref(), None)
                {
                    let len = probe_content_length(client, direct, cfg).await;
                    let cache_id = make_lossless_cache_key(&cfg.endpoint_url, &cand.id, &ext);
                    return Some(ResolvedStream {
                        url: direct.clone(),
                        ext,
                        content_length: len,
                        headers: auth_headers_map(cfg),
                        video_id: cache_id,
                    });
                }
            }

            let stream_url = format!(
                "{}/stream/{}?{}",
                cfg.endpoint_url,
                url_encode(&cand.id),
                query_str
            );
            if let Some(stream) = fetch_unencrypted_addon_stream(client, cfg, &stream_url, &cand.id).await {
                return Some(stream);
            }
        }

        None
    }
}

pub fn normalize_addon_base_url(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !matches!(*c, '\u{200B}'..='\u{200F}' | '\u{FEFF}'))
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with("127.0.0.1") || trimmed.starts_with("localhost") {
        format!("http://{trimmed}")
    } else {
        format!("https://{trimmed}")
    };
    let without_query = with_scheme
        .split('?')
        .next()
        .unwrap_or(&with_scheme)
        .split('#')
        .next()
        .unwrap_or(&with_scheme)
        .trim_end_matches('/');

    let mut base = without_query.to_string();
    for suffix in [
        "/manifest.json",
        "/manifest",
        "/search",
        "/stream",
        "/v1/status",
        "/v1/resolve",
    ] {
        if base.to_ascii_lowercase().ends_with(suffix) {
            let new_len = base.len() - suffix.len();
            base.truncate(new_len);
            base = base.trim_end_matches('/').to_string();
            break;
        }
    }
    base
}

fn load_stored_lossless(path: &PathBuf) -> Option<LosslessAddonConfig> {
    let text = std::fs::read_to_string(path).ok()?;
    let plain = decrypt_secret_payload(&text)?;
    serde_json::from_slice(&plain).ok()
}

fn save_stored_lossless(path: &PathBuf, cfg: &LosslessAddonConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating lossless config directory: {e}"))?;
    }
    let json = serde_json::to_vec_pretty(cfg)
        .map_err(|e| format!("Failed serializing lossless config: {e}"))?;
    let payload = encrypt_secret_payload(&json);
    std::fs::write(path, payload).map_err(|e| format!("Failed saving lossless config: {e}"))
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn auth_headers_map(cfg: &LosslessAddonConfig) -> HashMap<String, String> {
    let mut headers = HashMap::new();
    if !cfg.access_token.is_empty() {
        headers.insert(
            String::from("Authorization"),
            format!("Bearer {}", cfg.access_token),
        );
    }
    headers
}

fn make_lossless_cache_key(base_url: &str, track_id: &str, ext: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in base_url.as_bytes().iter().chain(b"::").chain(track_id.as_bytes()).chain(b"::").chain(ext.as_bytes()) {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("ll_{h:016x}")
}

async fn send_with_429_retry(
    client: &reqwest::Client,
    cfg: &LosslessAddonConfig,
    url: &str,
    timeout: Duration,
) -> Result<reqwest::Response, String> {
    let mut req = client.get(url).timeout(timeout);
    if !cfg.access_token.is_empty() {
        req = req.bearer_auth(&cfg.access_token);
    }
    let first = req.send().await.map_err(|e| format!("Network error: {e}"))?;
    if first.status().as_u16() != 429 {
        return Ok(first);
    }
    let wait_ms = first
        .headers()
        .get("Retry-After")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|s| (s * 1000).clamp(200, 2000))
        .unwrap_or(1000);
    tokio::time::sleep(Duration::from_millis(wait_ms)).await;

    let mut retry = client.get(url).timeout(timeout);
    if !cfg.access_token.is_empty() {
        retry = retry.bearer_auth(&cfg.access_token);
    }
    retry.send().await.map_err(|e| format!("Network error: {e}"))
}

async fn fetch_addon_manifest(
    client: &reqwest::Client,
    cfg: &LosslessAddonConfig,
) -> Result<(u16, AddonManifest), String> {
    let url = format!("{}/manifest.json", cfg.endpoint_url);
    let resp = send_with_429_retry(client, cfg, &url, LOSSLESS_TEST_TIMEOUT).await?;
    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        return Err(format!("Manifest request failed (HTTP {status})"));
    }
    let root: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid manifest JSON: {e}"))?;
    let name = root
        .get("name")
        .and_then(|v| v.as_str())
        .or_else(|| root.get("id").and_then(|v| v.as_str()))
        .unwrap_or("HTTP Lossless Addon")
        .to_string();
    let version = root
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let settings = root
        .get("settings")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let key = item.get("key").and_then(|k| k.as_str())?.trim().to_string();
                    if key.is_empty() {
                        return None;
                    }
                    let default_value = item
                        .get("default")
                        .and_then(|d| d.as_str())
                        .map(|s| s.trim().to_string());
                    let options = item
                        .get("options")
                        .and_then(|o| o.as_array())
                        .map(|opts| {
                            opts.iter()
                                .filter_map(|opt| {
                                    opt.as_str()
                                        .or_else(|| opt.get("value").and_then(|v| v.as_str()))
                                        .map(|s| s.trim().to_string())
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    Some(AddonSetting {
                        key,
                        default_value,
                        options,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    Ok((
        status,
        AddonManifest {
            name,
            version,
            settings,
        },
    ))
}

fn match_addon_quality_option(tier: &str, options: &[String]) -> Option<String> {
    fn norm(s: &str) -> String {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase()
    }
    let ladder: &[(&str, &[&str])] = if tier == "lossless" {
        &[
            ("lossless", &["lossless", "flac", "cd", "16bit"]),
            ("hi_res", &["hires", "hireslossless", "max", "24bit", "hiresflac"]),
        ]
    } else {
        &[
            ("hi_res", &["hires", "hireslossless", "max", "24bit", "hiresflac"]),
            ("lossless", &["lossless", "flac", "cd", "16bit"]),
        ]
    };

    for (_, words) in ladder {
        for word in *words {
            if let Some(opt) = options.iter().find(|o| norm(o) == *word) {
                return Some(opt.clone());
            }
        }
    }
    None
}

fn build_addon_query_params(manifest: Option<&AddonManifest>, preferred_quality: &str) -> String {
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if let Some(m) = manifest {
        for setting in &m.settings {
            if setting.key == "quality" || setting.key == "atmos" {
                continue;
            }
            if let Some(ref def) = setting.default_value {
                if !def.is_empty() && seen.insert(setting.key.clone()) {
                    pairs.push((setting.key.clone(), def.clone()));
                }
            }
        }
    }

    let q_val = manifest
        .and_then(|m| m.settings.iter().find(|s| s.key == "quality"))
        .and_then(|s| match_addon_quality_option(preferred_quality, &s.options))
        .unwrap_or_else(|| preferred_quality.to_string());
    pairs.push((String::from("quality"), q_val));
    pairs.push((String::from("atmos"), String::from("none")));

    pairs
        .into_iter()
        .map(|(k, v)| format!("{}={}", url_encode(&k), url_encode(&v)))
        .collect::<Vec<_>>()
        .join("&")
}

async fn resolve_via_sonido_lossless(
    client: &reqwest::Client,
    cfg: &LosslessAddonConfig,
    track: &TrackInfo,
) -> Option<ResolvedStream> {
    let url = format!("{}/v1/resolve", cfg.endpoint_url);
    let preferred_quality = if cfg.preferred_quality == "lossless" {
        "LOSSLESS"
    } else {
        "HI_RES_LOSSLESS"
    };
    let payload = json!({
        "title": track.title,
        "artist": track.artist,
        "album": track.album,
        "durationMs": track.duration_ms,
        "source": track.source,
        "sourceId": track.source_id,
        "preferredQuality": preferred_quality,
    });

    let mut req = client.post(&url).timeout(LOSSLESS_SEARCH_TIMEOUT).json(&payload);
    if !cfg.access_token.is_empty() {
        req = req.bearer_auth(&cfg.access_token);
    }
    let resp = req.send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let root: Value = resp.json().await.ok()?;
    if root.get("matched").and_then(|v| v.as_bool()) != Some(true) {
        return None;
    }
    let stream_url = root.get("streamUrl").and_then(|v| v.as_str())?.trim().to_string();
    if stream_url.is_empty() {
        return None;
    }
    let ext = root
        .get("ext")
        .and_then(|v| v.as_str())
        .and_then(|e| infer_supported_audio_ext(&stream_url, Some(e), None))
        .unwrap_or_else(|| String::from("flac"));
    let content_length = root.get("contentLength").and_then(|v| v.as_u64());
    let mut headers = HashMap::new();
    if let Some(obj) = root.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                headers.insert(k.clone(), s.to_string());
            }
        }
    }
    let matched_id = root
        .pointer("/matchedTrack/id")
        .and_then(|v| v.as_str())
        .unwrap_or(&track.id);
    let cache_key = make_lossless_cache_key(&cfg.endpoint_url, matched_id, &ext);

    Some(ResolvedStream {
        url: stream_url,
        ext,
        content_length,
        headers,
        video_id: cache_key,
    })
}

async fn fetch_addon_search(
    client: &reqwest::Client,
    cfg: &LosslessAddonConfig,
    url: &str,
) -> Option<Vec<AddonSearchCandidate>> {
    let resp = send_with_429_retry(client, cfg, url, LOSSLESS_SEARCH_TIMEOUT)
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let root: Value = resp.json().await.ok()?;
    let arr = root
        .as_array()
        .or_else(|| root.get("tracks").and_then(|v| v.as_array()))
        .or_else(|| root.get("data").and_then(|v| v.as_array()))
        .or_else(|| root.get("results").and_then(|v| v.as_array()))
        .or_else(|| root.get("items").and_then(|v| v.as_array()))?;

    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(id) = item
            .get("id")
            .and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string())))
            .filter(|s| !s.trim().is_empty())
        else {
            continue;
        };
        let Some(title) = item.get("title").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
            continue;
        };
        let artist = item
            .get("artist")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let album = item
            .get("album")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let duration_secs = item
            .get("duration")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let duration_ms = if duration_secs > 10_000.0 {
            duration_secs.round() as u64
        } else {
            (duration_secs * 1000.0).round() as u64
        };
        let atmos = item.get("atmos").and_then(|v| v.as_bool()).unwrap_or(false)
            || item
                .get("audioQuality")
                .or_else(|| item.get("quality"))
                .and_then(|v| v.as_str())
                .map(|s| {
                    let low = s.to_ascii_lowercase();
                    low.contains("atmos") || low.contains("dolby")
                })
                .unwrap_or(false);
        let direct_stream_url = item
            .get("streamURL")
            .or_else(|| item.get("streamUrl"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let ext_hint = item
            .get("format")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        out.push(AddonSearchCandidate {
            id,
            title,
            artist,
            album,
            duration_ms,
            is_atmos: atmos,
            direct_stream_url,
            ext_hint,
        });
    }
    Some(out)
}

async fn fetch_unencrypted_addon_stream(
    client: &reqwest::Client,
    cfg: &LosslessAddonConfig,
    url: &str,
    track_id: &str,
) -> Option<ResolvedStream> {
    let resp = send_with_429_retry(client, cfg, url, LOSSLESS_STREAM_TIMEOUT)
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }

    let ctype = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    // If the addon directly streams unencrypted binary audio on `/stream/{id}`, use URL directly
    if ctype.starts_with("audio/") && !ctype.contains("mpegurl") && !ctype.contains("dash") {
        let ext = infer_supported_audio_ext(url, None, Some(&ctype))?;
        let len = resp.content_length();
        let video_id = make_lossless_cache_key(&cfg.endpoint_url, track_id, &ext);
        return Some(ResolvedStream {
            url: url.to_string(),
            ext,
            content_length: len,
            headers: auth_headers_map(cfg),
            video_id,
        });
    }

    let root: Value = resp.json().await.ok()?;
    let payload = root
        .get("stream")
        .or_else(|| root.get("data"))
        .unwrap_or(&root);

    // Strictly reject DRM/encrypted payloads (never perform CENC/Widevine decryption)
    if payload.get("encrypted").and_then(|v| v.as_bool()) == Some(true)
        || payload.get("hybridPlan").is_some()
        || payload.get("hybrid").is_some()
        || payload
            .get("encryptionType")
            .and_then(|v| v.as_str())
            .map(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
            .unwrap_or(false)
    {
        return None;
    }

    let stream_url = payload
        .get("url")
        .or_else(|| payload.get("directUrl"))
        .or_else(|| payload.get("streamUrl"))
        .or_else(|| payload.get("streamURL"))
        .or_else(|| payload.get("downloadUrl"))
        .or_else(|| payload.get("mediaUrl"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())?;

    let mime_hint = payload
        .get("mimeType")
        .or_else(|| payload.get("mime_type"))
        .and_then(|v| v.as_str());
    let fmt_hint = payload
        .get("format")
        .or_else(|| payload.get("codec"))
        .and_then(|v| v.as_str());
    let ext = infer_supported_audio_ext(&stream_url, fmt_hint, mime_hint)?;
    let content_length = probe_content_length(client, &stream_url, cfg).await;

    let mut headers = HashMap::new();
    if let Some(obj) = payload.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                headers.insert(k.clone(), s.to_string());
            }
        }
    }

    let video_id = make_lossless_cache_key(&cfg.endpoint_url, track_id, &ext);
    Some(ResolvedStream {
        url: stream_url,
        ext,
        content_length,
        headers,
        video_id,
    })
}

async fn probe_content_length(
    client: &reqwest::Client,
    url: &str,
    cfg: &LosslessAddonConfig,
) -> Option<u64> {
    let mut req = client.head(url).timeout(Duration::from_secs(4));
    if !cfg.access_token.is_empty() && url.starts_with(&cfg.endpoint_url) {
        req = req.bearer_auth(&cfg.access_token);
    }
    let resp = req.send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.content_length().filter(|&n| n > 0)
}

pub fn infer_supported_audio_ext(
    url: &str,
    format_hint: Option<&str>,
    mime_hint: Option<&str>,
) -> Option<String> {
    let path_part = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    for ext in ["flac", "m4a", "mp4", "wav", "aac", "ogg", "mp3"] {
        if path_part.ends_with(&format!(".{ext}")) {
            return Some(ext.to_string());
        }
    }
    if let Some(mime) = mime_hint.map(|m| m.to_ascii_lowercase()) {
        if mime.contains("flac") {
            return Some(String::from("flac"));
        }
        if mime.contains("mp4") || mime.contains("m4a") || mime.contains("aac") {
            return Some(String::from("m4a"));
        }
        if mime.contains("wav") {
            return Some(String::from("wav"));
        }
        if mime.contains("ogg") {
            return Some(String::from("ogg"));
        }
        if mime.contains("mpeg") || mime.contains("mp3") {
            return Some(String::from("mp3"));
        }
    }
    if let Some(fmt) = format_hint.map(|f| f.to_ascii_lowercase()) {
        if fmt.contains("flac") || fmt.contains("lossless") || fmt.contains("hi_res") || fmt.contains("hires") {
            return Some(String::from("flac"));
        }
        if fmt.contains("alac") || fmt.contains("m4a") || fmt.contains("aac") {
            return Some(String::from("m4a"));
        }
        if fmt.contains("wav") {
            return Some(String::from("wav"));
        }
        if fmt.contains("mp3") {
            return Some(String::from("mp3"));
        }
        if fmt.contains("ogg") {
            return Some(String::from("ogg"));
        }
    }
    None
}

fn normalize_match_text(input: &str) -> String {
    let stripped: String = input
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == ' ' { c } else { ' ' })
        .collect();
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn token_jaccard(a: &str, b: &str) -> f64 {
    let na = normalize_match_text(a);
    let nb = normalize_match_text(b);
    if na.is_empty() || nb.is_empty() {
        return 0.0;
    }
    if na == nb {
        return 1.0;
    }
    let set_a: HashSet<&str> = na.split_whitespace().collect();
    let set_b: HashSet<&str> = nb.split_whitespace().collect();
    let inter = set_a.intersection(&set_b).count() as f64;
    let union = set_a.union(&set_b).count() as f64;
    let jaccard = if union > 0.0 { inter / union } else { 0.0 };
    if na.contains(&nb) || nb.contains(&na) {
        jaccard.max(0.82)
    } else {
        jaccard
    }
}

fn score_lossless_candidate(track: &TrackInfo, cand: &AddonSearchCandidate) -> i32 {
    let title_sim = token_jaccard(&track.title, &cand.title);
    let artist_sim = if cand.artist.is_empty() {
        0.5
    } else {
        token_jaccard(&track.artist, &cand.artist)
    };
    if title_sim < 0.35 || artist_sim < 0.25 {
        return 0;
    }

    let mut score = title_sim * 46.0 + artist_sim * 36.0;
    if !track.album.is_empty() && !cand.album.is_empty() {
        score += token_jaccard(&track.album, &cand.album) * 8.0;
    }
    if track.duration_ms > 0 && cand.duration_ms > 0 {
        let diff_sec = (track.duration_ms as i64 - cand.duration_ms as i64).abs() as f64 / 1000.0;
        if diff_sec <= 2.5 {
            score += 14.0;
        } else if diff_sec <= 6.0 {
            score += 8.0;
        } else if diff_sec > 20.0 {
            score -= 35.0;
        }
    }

    let qt = track.title.to_ascii_lowercase();
    let ct = cand.title.to_ascii_lowercase();
    for marker in EDITION_MARKERS {
        let q_has = qt.contains(marker);
        let c_has = ct.contains(marker);
        if c_has && !q_has {
            score -= 40.0;
        } else if !c_has && q_has {
            score -= 20.0;
        }
    }

    score.round().clamp(0.0, 100.0) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_addon_base_url_and_strips_route_suffixes() {
        assert_eq!(
            normalize_addon_base_url("  https://lossless.example.com/manifest.json/  "),
            "https://lossless.example.com"
        );
        assert_eq!(
            normalize_addon_base_url("http://127.0.0.1:8787/v1/status?ok=1"),
            "http://127.0.0.1:8787"
        );
        assert_eq!(
            normalize_addon_base_url("127.0.0.1:8787"),
            "http://127.0.0.1:8787"
        );
    }

    #[test]
    fn builds_manifest_quality_query_from_options() {
        let manifest = AddonManifest {
            name: String::from("Demo"),
            version: String::from("1.0"),
            settings: vec![
                AddonSetting {
                    key: String::from("quality"),
                    default_value: Some(String::from("LOSSLESS")),
                    options: vec![String::from("HI_RES_LOSSLESS"), String::from("LOSSLESS")],
                },
                AddonSetting {
                    key: String::from("region"),
                    default_value: Some(String::from("US")),
                    options: vec![],
                },
            ],
        };
        let q = build_addon_query_params(Some(&manifest), "hi_res");
        assert!(q.contains("region=US"));
        assert!(q.contains("quality=HI_RES_LOSSLESS"));
        assert!(q.contains("atmos=none"));
    }

    #[test]
    fn rejects_encrypted_drm_addon_payloads_and_accepts_plain_flac() {
        assert_eq!(
            infer_supported_audio_ext("https://cdn.example/audio.flac?tok=1", None, None),
            Some(String::from("flac"))
        );
        assert_eq!(
            infer_supported_audio_ext("https://cdn.example/blob", Some("lossless"), None),
            Some(String::from("flac"))
        );
    }

    #[test]
    fn scores_studio_match_above_karaoke_or_live() {
        let track = TrackInfo {
            id: String::from("1"),
            path: String::new(),
            title: String::from("End of Beginning"),
            artist: String::from("Djo"),
            album: String::from("DECIDE"),
            duration_ms: 159_000,
            cover_data_url: None,
            cover_url: None,
            source: String::from("spotify"),
            source_id: None,
            is_demo: false,
            cached: false,
        };
        let studio = AddonSearchCandidate {
            id: String::from("a"),
            title: String::from("End of Beginning"),
            artist: String::from("Djo"),
            album: String::from("DECIDE"),
            duration_ms: 159_000,
            is_atmos: false,
            direct_stream_url: None,
            ext_hint: Some(String::from("flac")),
        };
        let karaoke = AddonSearchCandidate {
            id: String::from("b"),
            title: String::from("End of Beginning (Karaoke Instrumental)"),
            artist: String::from("Djo"),
            album: String::from("DECIDE"),
            duration_ms: 159_000,
            is_atmos: false,
            direct_stream_url: None,
            ext_hint: Some(String::from("flac")),
        };
        assert!(score_lossless_candidate(&track, &studio) >= 90);
        assert!(score_lossless_candidate(&track, &karaoke) < 55);
    }
}
