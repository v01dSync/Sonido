# Sonido Changelog

## Latest Release

### Windows 10 & 11 Compatibility, Stability & UI Scale
- Fixed **Settings** failing to open on **Windows 10** (`each_key_duplicate` crash caused by duplicate WASAPI audio device names): deduplicated output devices in Rust (`list_output_devices`) and switched to index-safe Svelte keys across **Settings**, **Audio Output**, **Queue**, and **Discover**.
- Added accurate `RtlGetVersion` Windows 10 vs. Windows 11 detection (`winCompat.ts`): tuned lighter Liquid Glass blurs on Windows 10 while keeping Windows 11 at full `blur(36px)`, removed heavy nested `backdrop-filter` passes inside scrollable cards/rows, removed `will-change: scroll-position`, capped backdrop blur on Windows 10, made the sidebar/topbar DPI-safe, added vertical slider fallbacks, and set `ES2020 / Chrome95 / Edge95` build targets.
- Added global UI error/rejection reporting, crisp inline SVG Settings icon, auto scroll-to-top on tab changes, and **84%** native WebView zoom for balanced desktop proportions.

### Multi-Provider Search & Official Audio Matching
- Replaced single-provider search with a **4-provider concurrent search & ranking engine** (**YouTube Music All** with Top Result card, **YouTube Music Songs** with fixed `params`, **JioSaavn** with `play_count` + `500×500` covers, and **iTunes**), heavily filtering karaoke, slowed+reverb, covers, and phonk noise so originals like *One Dance* rank #1.
- Added **`musicVideoType` official-audio matching** (`ATV` studio audio > `OMV` official MV > `UGC`), preserved bilingual titles (e.g. *オトノケ - Otonoke*), enforced strict title gating + artist/duration/cover penalties (including Japanese karaoke/cover tags), respected explicit cover/remix/live targets, and enforced `MIN_PLAYBACK_MATCH_SCORE` on fallback retries.

### Now Playing Lyrics Glow, Fluid Scrolling & Home Refresh
- Upgraded **Now Playing** word-sweep lyrics in both **Liquid Glass** (song-color themed) and **Material 3 Duotone Horizon** with feathered per-glyph glow clipped softly to the live playhead, proportional word-by-word sweeps for line-synced tracks, continuous zero-snap cosine-envelope lift & wobble, generous padding (zero box clipping), and Devanagari/Indic matra-safe bounds (`line-height: 1.38`).
- Added global frame-rate-independent **inertial smooth scrolling** (`smoothScroll.ts`) across every view, list, sidebar, popover, modal, and horizontal shelf (preserving trackpad gestures, scrollbar drags, and Low-End mode).
- Added **`F`** fullscreen toggle shortcut scoped to **Now Playing**.
- Added an always-visible **Refresh Discover** button in the **Home** header that refreshes recommendations + active search and reshuffles **Speed dial** and **Mixes** with fresh `tastePicks`.

## Previous Updates
- **Material 3 Duotone Horizon Stage & Dynamic Song-Color Theme:** Added the full-screen Duotone Horizon stage (two-tone portrait, 18 GPU `scaleY` capsule EQ bars, wavy seekbar, squircle Play/Pause), dynamic song-color theming across M3 Now Playing & shell, **Listen on Sonido** Discord RPC button, **Buy Me a Chai** Support card & badge, and refreshed README/banner.
- **Minor Update & Bug Fixes:** Fixed custom image/video backgrounds shifting left when **Background Blur** is set between `1%` and `100%`, and switched to smooth centered proportional overscaling (`1.000` → `1.200`).
