# Sonido Changelog

## Latest Release

### Queue Management
- Added a **Clear Queue** button in the queue toolbar to empty the queue and stop playback cleanly.
- Added a **Remove (`✕`)** button on every queued track row to remove specific songs without disrupting playback.
- Playing a different song (or playlist/mix) now clears the previous queue first and starts fresh from the new selection.
- Removed the numeric queue count badge from the Queue & Library sidebar button.

### Now Playing
- Hid the redundant bottom player dock while viewing **Now Playing** so the stage expands cleanly.
- Added a volume slider with mute/unmute toggle and live percentage readout directly inside **Now Playing**.

### Appearance & Custom Background
- Added **Custom Background & Blur** in **Settings**: upload a PNG/JPG/WebP/GIF wallpaper (large images auto-resize for smooth saving) with **Reset to Album Art**.
- Uploading a custom background automatically switches to it and resets blur to `0%`.
- Added a **Background Blur** toggle that reveals a `0%`–`100%` blur slider bar and works on both custom backgrounds and dynamic album art.

## Previous Updates
- YTM Premium `256 kbps` AAC (`itag 141`) playback via authenticated `WEB_REMIX` + sandboxed `base.js` cipher/`n` bridge, with truthful bitrate/tier labels.
- Background PC lag fixes: removed global `ABOVE_NORMAL_PRIORITY_CLASS` and `timeBeginPeriod(1)`, gated 60 Hz FFT / RAF / GPU blur work strictly to focused foreground usage, and idled overlays when paused.
- Upgraded YouTube Music, Google CDN, Apple/iTunes, and Spotify cover art to crisp `1200×1200` hi-res across Home, Queue, Downloads, and Now Playing.
- Added in-app Changelog under **Settings → Software Updates**, a one-time **What's New** popup after updates, and synced GitHub Release notes.
