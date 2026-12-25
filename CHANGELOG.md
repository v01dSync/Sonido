# Sonido Changelog

## Latest Release

### Optional Lossless Audio & 320 kbps Fallback
- Added optional Bring-Your-Own-Key (BYOK) **Lossless Audio (Muzo Data API)** support (**OFF by default**), with Windows DPAPI-encrypted local key storage and a masked key hint.
- Uses dedicated `/api/v1/stream/lossless` (FLAC, verified via `fLaC` magic bytes) and `/api/v1/stream/aac` (320 kbps AAC) endpoints with automatic failover across all 3 CDN worker nodes and graceful fallback to YouTube Music on `404` / `429` / network errors.
- Added truthful bitrate/tier labels (real FLAC `STREAMINFO` bit depth/sample rate and `320k AAC Fallback`), live daily quota readout (`remaining / limit`, resets `00:00 UTC`), and optional free `/api/v1/stream/add` queueing for missing tracks.
- Added **Preferred Audio Quality** dropdown in **Settings → Playback Transitions & Loudness** defaulting to **Highest Available** (`highest`, `lossless`, `320k`, `256k`, `128k`).

### Lyrics Sync & Offline Downloads
- Added the gated **`Muzo`** lyrics provider option (shown only when the API is enabled, key saved, and credits remain; auto-reverts to `Auto` on `0` credits and caches fetched lyrics locally).
- Automatically downloads lyrics whenever a song is manually downloaded or auto-saved after 3 plays, strictly prioritizing **Syllable → Word → Line → Plain**.
- Added support for LastWave `syllables` field alias and `"syllable"` / `"syllables"` / `"char"` sync types, ranked above plain word sync.

## Previous Updates
- Gapless Playback, Equal-Power S-curve Crossfade (`1.0s–12.0s`), Loudness Normalization (`-16` / `-14` / `-11 dB`), and instant/prefetched lyrics switching with transition race fix.
- Custom Backgrounds: native lossless `sonidobg://` streaming for images, animated GIFs, and looping `.mp4` / `.m4v` / `.webm` / `.mov` videos, with `32%` default album-art blur and `0%` blur on custom wallpaper upload.
- Multi-Monitor Ambient Edge Glow: auto-detect connected displays with **Follow App Window**, **All Monitors**, and **Specific Monitor** modes.
- Spotify Sync & Playlists: full pagination up to 10,000 tracks / 5,000 Liked Songs / 1,000 playlists, live refresh on sync/open/focus, and a **↻ Sync** button.
- Queue Management: **Clear Queue**, per-track remove (`✕`), replace-queue on playing a new song/playlist, and removed sidebar queue count badge.
- Now Playing: hid redundant bottom dock on Now Playing and added inline volume slider with mute toggle and live `%`.
- Added **Custom Background & Blur** upload and global `0%`–`100%` blur toggle/slider.
- YTM Premium `256 kbps` AAC (`itag 141`) playback via authenticated `WEB_REMIX` + sandboxed `base.js` cipher/`n` bridge, with truthful bitrate/tier labels.
- Background PC lag fixes: removed global `ABOVE_NORMAL_PRIORITY_CLASS` and `timeBeginPeriod(1)`, gated 60 Hz FFT / RAF / GPU blur work strictly to focused foreground usage, and idled overlays when paused.
- Upgraded YouTube Music, Google CDN, Apple/iTunes, and Spotify cover art to crisp `1200×1200` hi-res across Home, Queue, Downloads, and Now Playing.
- Added in-app Changelog under **Settings → Software Updates**, a one-time **What's New** popup after updates, and synced GitHub Release notes.
