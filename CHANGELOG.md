# Sonido Changelog

## Latest Release

### System Tray, Mini-Player & Drag-and-Drop Queue Reordering
- Added a native **Windows system tray icon** with live track tooltip, **Show / Hide Sonido**, **Play / Pause**, **Previous**, **Next**, **Mini Player**, **Close to System Tray** toggle (OFF by default, persisted in `tray_config.json`), and **Quit Sonido**.
- Added a sleek, compact always-on-top **Mini-Player mode** (`392×128`) with draggable header, album art, clickable progress bar, playback controls, **Expand** (restores previous size & zoom), and **Hide to Tray**.
- Added smooth pointer-based **drag-and-drop queue reordering** (`⋮⋮` handle, glowing drop line, edge auto-scroll, `Alt+↑`/`↓` support) that preserves the active song and re-stages gapless/crossfade transitions.
- Fixed **YTM Premium `256 kbps` (`itag 141`)** quality propagation across HTTP `403` refreshes, `prefetch_track`, and `download_track`, and persisted `bitrate_kbps` in the cache manifest.

### Custom & Two-Way Synced Playlists (Local / YouTube Music / Spotify)
- Added a unified **Create Playlist** & **Add to Playlist** modal supporting **Local** (offline mix with rename/delete/remove), **YouTube Music** (InnerTube create/add/remove), and **Spotify** (`playlist-modify-*` scopes, `spclient` fallback + rootlist pinning on HTTP `429`, silent hidden WebView2 token refresh, `/items` endpoint support, and cross-service track matching).
- Added **My Playlists** tab, **+ New Playlist** button, **`+`** Add-to-Playlist buttons across Queue, Downloads, Playlists & Search, and filtered **Liked Songs** out of the picker.

### Multi-Provider Word/Syllable Lyrics & Now Playing Settings Popover
- Added **PaxSenix (Apple TTML)**, **LRC Red (Word TTML)**, **KuGou (Syllable KRC)**, **SimpMusic** (exact YouTube `videoId`), **QQ Music**, live **LyricsPlus (`binimum.org`)** mirror, and optional **Musixmatch Richsync** (user token), all guarded by strict **edition parity & duration-tolerance matching** (`score_lyrics_match` + timeline validation).
- Added automatic **lyrics timing offset reset** whenever the song changes.
- Added a compact **Now Playing Settings popover** (frosted glassmorphic in **Liquid Glass**, dynamic song-color M3 themed in **Duotone Horizon**) with an expandable drawer-style **Provider** picker, **Refresh**, **Romanize Lyrics** toggle, **Timing Offset**, and Stage view shortcuts.
- Refreshed `README.md` features, **Now Playing** screenshot, and `docs/banner.png`.

## Previous Updates
- **Windows 10 & 11 Compatibility, Multi-Provider Search & Fluid Lyrics Glow:** Fixed Windows 10 Settings crash (`each_key_duplicate`), added `RtlGetVersion` compositor tuning & 84% zoom, 4-provider search with official audio matching, feathered song-color Hindi matra-safe lyrics glow, fluid inertial scrolling, **`F`** fullscreen shortcut, and Home **Refresh Discover** button.
- **Material 3 Duotone Horizon Stage & Dynamic Song-Color Theme:** Added the full-screen Duotone Horizon stage (two-tone portrait, 18 GPU `scaleY` capsule EQ bars, wavy seekbar, squircle Play/Pause), dynamic song-color theming across M3 Now Playing & shell, **Listen on Sonido** Discord RPC button, **Buy Me a Chai** Support card & badge, and refreshed README/banner.
