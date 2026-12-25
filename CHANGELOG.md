# Sonido Changelog

## Latest Release

### Gapless Playback, Crossfade & Loudness Normalization
- Added dual-source **Gapless Playback** (enabled by default) for seamless track transitions without resetting the audio ring buffer.
- Added **Equal-Power Crossfade (`1.0s–12.0s`)** (OFF by default) using a raised-cosine S-curve envelope, per-sample gain smoothing, and soft-knee peak limiting for smooth blends (automatically skipped on Repeat One, manual skips, and tracks under 10 s).
- Added **Loudness Normalization** (OFF by default) using YouTube `loudnessDb` metadata and local `REPLAYGAIN` / `R128` tags (clamped `[-18, +6] dB`) with **Quiet (`-16 dB`)**, **Normal (`-14 dB`)**, and **Loud (`-11 dB`)** targets.
- Added the **Playback Transitions & Loudness** card in **Settings**, persisted to `playback_config.json`.

### Instant Lyrics Switching & Transition Sync
- Added upcoming-track lyrics prefetching and synchronous cache emission on track change so synced lyrics switch instantaneously.
- Fixed the race condition on gapless/crossfade transitions where `sonido://lyrics` arrived ahead of `sonido://track-transition`, eliminating persistent `NO LYRICS` states.
- Added a clean `LOADING...` state while fetching uncached lyrics, snapped scroll to the top on new tracks, and tightened lyric line transition timing.

## Previous Updates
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
