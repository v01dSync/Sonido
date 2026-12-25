# Sonido Changelog

## Latest Release

### Custom Backgrounds (Images, GIFs & Video)
- Switched custom wallpapers to native lossless file streaming (`sonidobg://` with HTTP `206` range requests) — zero quality loss, instant loading, and no `localStorage` size limit.
- Added support for animated **GIF** and looping **`.mp4` / `.m4v` / `.webm` / `.mov`** video backgrounds (videos automatically pause when unfocused/minimized).
- Set default album-art blur to **`32%`** when no custom background is set (and restored automatically on **Reset to Album Art**), while picking a custom wallpaper resets blur to **`0%`**.

### Multi-Monitor Ambient Edge Glow
- Added auto-detection of connected displays with an **Ambient Edge Glow Displays** card in **Settings** (plus the topbar Glow popover).
- Added display modes: **Follow App Window** (default — moves glow when dragging Sonido to another monitor), **All Monitors** (60 Hz FFT synced across every screen), and **Specific Monitor**.

### Spotify Sync & Playlists
- Fixed incomplete Spotify playlists by paginating up to **10,000 tracks** per playlist (`limit=100`), **5,000 Liked Songs**, and **1,000 playlists** (`limit=50`).
- Live-refreshed imported and Spotify Web playlists on sync and on open instead of serving stale cached snapshots, and raised Web playlist discovery from 25 to 100.
- Added automatic background refresh for open Spotify playlists when Sonido regains focus (and every 15 s while focused), plus a **↻ Sync** button in the playlist header.

## Previous Updates
- Queue Management: **Clear Queue**, per-track remove (`✕`), replace-queue on playing a new song/playlist, and removed sidebar queue count badge.
- Now Playing: hid redundant bottom dock on Now Playing and added inline volume slider with mute toggle and live `%`.
- Added **Custom Background & Blur** upload and global `0%`–`100%` blur toggle/slider.
- YTM Premium `256 kbps` AAC (`itag 141`) playback via authenticated `WEB_REMIX` + sandboxed `base.js` cipher/`n` bridge, with truthful bitrate/tier labels.
- Background PC lag fixes: removed global `ABOVE_NORMAL_PRIORITY_CLASS` and `timeBeginPeriod(1)`, gated 60 Hz FFT / RAF / GPU blur work strictly to focused foreground usage, and idled overlays when paused.
- Upgraded YouTube Music, Google CDN, Apple/iTunes, and Spotify cover art to crisp `1200×1200` hi-res across Home, Queue, Downloads, and Now Playing.
- Added in-app Changelog under **Settings → Software Updates**, a one-time **What's New** popup after updates, and synced GitHub Release notes.
