# Sonido Changelog

## Latest Release

### Audio & Streaming
- Added YouTube Music Premium `256 kbps` AAC (`itag 141`) playback via authenticated `WEB_REMIX` + sandboxed `base.js` cipher/`n` bridge, with automatic fallback for Free accounts.
- Added truthful bitrate and stream tier labels in Now Playing (`YTM Premium`, `Spotify Match · YTM Premium`, or `YouTube Stream · Lossy`).

### Performance & Background Playback
- Eliminated background PC lag by removing global `ABOVE_NORMAL_PRIORITY_CLASS` and `timeBeginPeriod(1)` overhead while keeping EcoQoS disabled for glitch-free audio.
- Gated 60 Hz FFT computation, heavy `requestAnimationFrame` loops, and Liquid Glass GPU blurs to focused foreground usage, pausing idle overlay redraws cleanly.

### Artwork & UI
- Upgraded YouTube Music, Google CDN, Apple/iTunes, and Spotify cover art to crisp `1200×1200` hi-res across Home, Queue, Downloads, and Now Playing (including cached tracks).

### Updates & Release Notes
- Added built-in Changelog below **Settings → Software Updates**, a one-time **What's New** popup on first open after updating, and synced release notes on GitHub Releases.

## Previous Updates
- Background tab stutter fixes, Liquid Glass UI polish, Cinema Stage Messages & Code IDE themes, and GitHub Beta templates.
