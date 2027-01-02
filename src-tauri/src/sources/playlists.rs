use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::models::{PlaylistSummary, TrackInfo};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPlaylist {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tracks: Vec<TrackInfo>,
    #[serde(default)]
    pub created_at_ms: u64,
    #[serde(default)]
    pub updated_at_ms: u64,
}

impl LocalPlaylist {
    pub fn to_summary(&self) -> PlaylistSummary {
        let subtitle = if !self.description.trim().is_empty() {
            Some(self.description.trim().to_string())
        } else {
            Some(String::from("Local Playlist"))
        };
        let cover_url = self
            .tracks
            .iter()
            .find_map(|t| t.cover_url.clone().filter(|u| !u.trim().is_empty()));
        PlaylistSummary {
            id: self.id.clone(),
            provider: String::from("local"),
            title: self.title.clone(),
            subtitle,
            cover_url,
            track_count: self.tracks.len(),
            is_liked_songs: false,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocalPlaylistStore {
    #[serde(default)]
    playlists: Vec<LocalPlaylist>,
    #[serde(default)]
    seq: u64,
}

pub struct LocalPlaylistsManager {
    path: PathBuf,
    store: Mutex<LocalPlaylistStore>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn normalize_key(artist: &str, title: &str) -> String {
    let clean = |s: &str| -> String {
        s.to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == ' ')
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!("{}::{}", clean(artist), clean(title))
}

fn load_store(path: &PathBuf) -> LocalPlaylistStore {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<LocalPlaylistStore>(&raw).ok())
        .unwrap_or_default()
}

fn save_store(path: &PathBuf, store: &LocalPlaylistStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let json = serde_json::to_vec_pretty(store)
        .map_err(|e| format!("Failed serializing local playlists: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Failed writing local playlists: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("Failed saving local playlists: {e}"))
}

impl LocalPlaylistsManager {
    pub fn new(path: PathBuf) -> Self {
        let store = load_store(&path);
        Self {
            path,
            store: Mutex::new(store),
        }
    }

    pub fn list_summaries(&self) -> Vec<PlaylistSummary> {
        let Ok(guard) = self.store.lock() else {
            return Vec::new();
        };
        guard.playlists.iter().map(LocalPlaylist::to_summary).collect()
    }

    pub fn get_tracks(&self, playlist_id: &str) -> Result<Vec<TrackInfo>, String> {
        let guard = self
            .store
            .lock()
            .map_err(|_| String::from("Local playlist store unavailable"))?;
        guard
            .playlists
            .iter()
            .find(|p| p.id == playlist_id)
            .map(|p| p.tracks.clone())
            .ok_or_else(|| String::from("Local playlist not found"))
    }

    pub fn create(&self, title: &str, description: &str) -> Result<PlaylistSummary, String> {
        let clean_title = title.trim();
        if clean_title.is_empty() {
            return Err(String::from("Playlist name cannot be empty."));
        }
        let mut guard = self
            .store
            .lock()
            .map_err(|_| String::from("Local playlist store unavailable"))?;
        guard.seq = guard.seq.saturating_add(1);
        let ts = now_ms();
        let id = format!("local_{ts}_{}", guard.seq);
        let pl = LocalPlaylist {
            id,
            title: clean_title.to_string(),
            description: description.trim().to_string(),
            tracks: Vec::new(),
            created_at_ms: ts,
            updated_at_ms: ts,
        };
        let summary = pl.to_summary();
        guard.playlists.insert(0, pl);
        save_store(&self.path, &guard)?;
        Ok(summary)
    }

    pub fn rename(&self, playlist_id: &str, title: &str) -> Result<Vec<PlaylistSummary>, String> {
        let clean_title = title.trim();
        if clean_title.is_empty() {
            return Err(String::from("Playlist name cannot be empty."));
        }
        let mut guard = self
            .store
            .lock()
            .map_err(|_| String::from("Local playlist store unavailable"))?;
        let pl = guard
            .playlists
            .iter_mut()
            .find(|p| p.id == playlist_id)
            .ok_or_else(|| String::from("Local playlist not found"))?;
        pl.title = clean_title.to_string();
        pl.updated_at_ms = now_ms();
        save_store(&self.path, &guard)?;
        Ok(guard.playlists.iter().map(LocalPlaylist::to_summary).collect())
    }

    pub fn delete(&self, playlist_id: &str) -> Result<Vec<PlaylistSummary>, String> {
        let mut guard = self
            .store
            .lock()
            .map_err(|_| String::from("Local playlist store unavailable"))?;
        let before = guard.playlists.len();
        guard.playlists.retain(|p| p.id != playlist_id);
        if guard.playlists.len() == before {
            return Err(String::from("Local playlist not found"));
        }
        save_store(&self.path, &guard)?;
        Ok(guard.playlists.iter().map(LocalPlaylist::to_summary).collect())
    }

    pub fn add_track(&self, playlist_id: &str, track: TrackInfo) -> Result<(usize, bool), String> {
        let mut guard = self
            .store
            .lock()
            .map_err(|_| String::from("Local playlist store unavailable"))?;
        let pl = guard
            .playlists
            .iter_mut()
            .find(|p| p.id == playlist_id)
            .ok_or_else(|| String::from("Local playlist not found"))?;
        let candidate_key = normalize_key(&track.artist, &track.title);
        let duplicate = pl.tracks.iter().any(|existing| {
            existing.id == track.id
                || (existing.source == track.source
                    && !candidate_key.is_empty()
                    && candidate_key != "::"
                    && normalize_key(&existing.artist, &existing.title) == candidate_key)
        });
        if duplicate {
            return Ok((pl.tracks.len(), false));
        }
        pl.tracks.push(track);
        pl.updated_at_ms = now_ms();
        let count = pl.tracks.len();
        save_store(&self.path, &guard)?;
        Ok((count, true))
    }

    pub fn remove_track(&self, playlist_id: &str, track_id: &str) -> Result<usize, String> {
        let mut guard = self
            .store
            .lock()
            .map_err(|_| String::from("Local playlist store unavailable"))?;
        let pl = guard
            .playlists
            .iter_mut()
            .find(|p| p.id == playlist_id)
            .ok_or_else(|| String::from("Local playlist not found"))?;
        pl.tracks.retain(|t| t.id != track_id);
        pl.updated_at_ms = now_ms();
        let count = pl.tracks.len();
        save_store(&self.path, &guard)?;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: &str, source: &str, title: &str, artist: &str) -> TrackInfo {
        TrackInfo {
            id: id.to_string(),
            path: String::new(),
            title: title.to_string(),
            artist: artist.to_string(),
            album: String::from("Album"),
            duration_ms: 180_000,
            cover_data_url: None,
            cover_url: Some(String::from("https://img.example/cover.jpg")),
            source: source.to_string(),
            source_id: Some(id.to_string()),
            is_demo: false,
            cached: false,
        }
    }

    #[test]
    fn local_playlist_crud_dedup_and_persistence() {
        let path = std::env::temp_dir().join("sonido_local_playlists_test.json");
        let _ = fs::remove_file(&path);

        let mgr = LocalPlaylistsManager::new(path.clone());
        let created = mgr.create("Late Night", "Mixed favorites").unwrap();
        assert_eq!(created.provider, "local");
        assert_eq!(created.track_count, 0);

        let t1 = sample("ytm1", "ytm", "Safar", "Bayaan");
        let t2 = sample("sp1", "spotify", "Blinding Lights", "The Weeknd");
        assert_eq!(mgr.add_track(&created.id, t1.clone()).unwrap(), (1, true));
        assert_eq!(mgr.add_track(&created.id, t1).unwrap(), (1, false));
        assert_eq!(mgr.add_track(&created.id, t2).unwrap(), (2, true));

        let reloaded = LocalPlaylistsManager::new(path.clone());
        let summaries = reloaded.list_summaries();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].track_count, 2);
        assert_eq!(summaries[0].cover_url.as_deref(), Some("https://img.example/cover.jpg"));

        let renamed = reloaded.rename(&created.id, "Night Drive").unwrap();
        assert_eq!(renamed[0].title, "Night Drive");

        assert_eq!(reloaded.remove_track(&created.id, "ytm1").unwrap(), 1);
        assert_eq!(reloaded.get_tracks(&created.id).unwrap().len(), 1);

        let after_del = reloaded.delete(&created.id).unwrap();
        assert!(after_del.is_empty());

        let _ = fs::remove_file(&path);
    }
}
