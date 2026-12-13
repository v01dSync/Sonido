<div align="center">

# Sonido

**A native Rust + Tauri v2 + Svelte 5 desktop music player with an Apple Liquid Glass UI, YouTube Music & Spotify integration, smart autoplay, offline repeat-listen Downloads, 64-bit parametric AutoEQ DSP, multi-provider word-synced lyrics with transliteration, Cinema Stage (including Code IDE mode), Discord Rich Presence, and signed auto-updates.**

[![Status](https://img.shields.io/badge/Status-Beta%20%2F%20Under%20Development-yellow?style=flat-square)](https://github.com/v01dSync/Sonido)
[![Releases](https://img.shields.io/github/v/release/v01dSync/Sonido?style=flat-square&label=Latest%20Release)](https://github.com/v01dSync/Sonido/releases)
[![PRs Closed](https://img.shields.io/badge/Pull%20Requests-Closed%20During%20Beta-red?style=flat-square)](#)
[![Rust](https://img.shields.io/badge/Backend-Rust-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Tauri v2](https://img.shields.io/badge/Shell-Tauri%20v2-24C8D8?style=flat-square&logo=tauri)](https://v2.tauri.app/)
[![Svelte 5](https://img.shields.io/badge/Frontend-Svelte%205%20%2B%20TS-FF3E00?style=flat-square&logo=svelte)](https://svelte.dev/)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue?style=flat-square)](LICENSE)

</div>

---

> **Repository:** [`v01dSync/Sonido`](https://github.com/v01dSync/Sonido) · *(Formerly named **Echo** — now **Sonido**)*
>
> **Beta Notice — Pull Requests Closed:** Sonido is currently in active beta development on Windows desktop (`Rust + Tauri v2 + Svelte 5`). Please do not open Pull Requests while the project is in Beta; bug reports and UI/feature feedback can be posted in [Issues](https://github.com/v01dSync/Sonido/issues).

---

## Features

### Apple Liquid Glass UI & Desktop Shell (`Svelte 5 + TypeScript`)
- **Dark & Light Glass Modes** — Smoked obsidian dark glass and pearlescent light glass with monochrome header controls, GPU-isolated blurred album-art backdrop, floating bottom pill dock, and collapsible minimal icon sidebar.
- **Low-End Smooth Mode** — Toggle in Settings that disables heavy `backdrop-filter` blurs and caps visualizer updates at ~30 Hz to conserve GPU/CPU on older hardware without touching audio quality.
- **Dedicated Desktop Views** — `Home` (Speed dial songs, **Recommended for your taste** with live Refresh, Jump back in playlists, and blended Song mixes), `Discover` (click-to-play rows + `⋯` action menu with *Play Now*, *Play Next*, *Add to Queue*, and *Download for Offline*), `Now Playing` (with interactive waveform scrubber & live spectrum strip), `Queue & Library` (`Active Queue`, `YouTube Music`, `Spotify`, and `Downloaded`), `Synced Lyrics`, and `Settings`.
- **Playback Controls & Smart Auto-Add (`∞`)** — Native **Shuffle**, **Repeat (`Off` / `All` / `One`)**, and **Auto-Add (`∞`)** queue continuation blending official studio audio recommendations from YouTube Music & Spotify (filtering out live performances, music videos, and UGC).
- **Topbar Downloads Shortcut** — Dedicated **Downloads** pill in the header jumping straight to your saved offline library.

### Connected Accounts (`YouTube Music` & `Spotify`)
- **YouTube Music Integration** — Built-in WebView sign-in or cookie import (encrypted at rest via Windows DPAPI) syncing library playlists, liked songs, home recommendations, and radio-seeded taste mixes.
- **Spotify Integration** — Connect via embedded Spotify Web session, `sp_dc` cookie, optional OAuth 2.0 PKCE, or paste any Spotify playlist/album/track link directly with per-track `oembed` artwork backfill and unified search switching (`All` / `YTM` / `Spotify`).

### Audio Engine & Honest Codec Reporting (`Rust`)
- **Multi-Format Native Decoding** — Pure-Rust decoding via `symphonia` supporting `MP3`, `FLAC`, `OGG / Vorbis`, `AAC`, `M4A / ISOMP4`, `WAV`, `PCM`, and `ALAC`.
- **64-Bit Real-Time AutoEQ & Parametric DSP** (`audio/dsp.rs`) — Double-precision biquad filters (`PK`, `LSC`, `HSC`, `LP`, `HP`), auto headroom preamp compensation, 10-band rack, target presets (`Flat Reference`, `Harman Neutral`, `Warm Acoustic`, `Vocal Clarity`, `V-Shape Punch`), and EqualizerAPO / AutoEQ `.txt` import or paste.
- **Honest Audio Quality Telemetry** — Reads real stream/container metadata from the active decoder (`AAC · 44.1 kHz (YouTube Stream · Lossy)`, `MP3 · 44.1 kHz (Lossy)`, or true `FLAC · 24-bit / 96.0 kHz (Lossless Hi-Res)`).
- **Low-Latency Output & Device Switching** — Native playback over `cpal` + lock-free `ringbuf` with runtime output device switching.
- **60Hz Real-Time FFT Analysis** — 1024-point Hann-windowed `rustfft` computing `sub_bass`, `bass`, `mid`, `high`, `energy`, beat onset detection, and a 32-band spectrum streamed over Tauri IPC channels.
- **OS Media Key Integration** — Hardware play/pause/next/previous controls and Windows media session metadata via `souvlaki`.
- **Local Library & Drag-and-Drop** — Import individual audio files, recursively scan folders (`walkdir`), or drag-and-drop tracks with tag & cover art extraction (`lofty`).

### Streaming, Smart Downloads & Offline Playback
- **Music Search & Discovery** — Track search backed by YouTube Music InnerTube, Spotify catalog, and iTunes metadata fallback (`sources/search.rs`).
- **Progressive HTTP Range Streaming with 403 Recovery** (`puller.rs` + `cache.rs`) — Resolves direct audio streams via InnerTube (`VISIONOS` + `visitorData` auto-refresh, 1 MiB `IOS` guard, alternate match fallback, and Piped fallback) with sequential 512 KB HTTP `Range` streaming and automatic mid-stream 403 URL recovery.
- **Smart Repeat-Listen Downloads & Offline Mode** — Songs stream smoothly via temporary `.part` staging and automatically save to **Downloads** once you listen ≥30s across **3 plays** by default (or immediately when clicking **Download** / **Download Playlist**). Downloaded YouTube Music and Spotify tracks store full metadata & aliases in `index.json` so they play **100% offline**.
- **Configurable Limits & Least-Heard Eviction** — Pick storage limit (`500 MB`–`5 GB` or custom `MB`/`GB`) and auto-save play count (`2`, `3`, `5`, or custom) in Settings; when storage is full, the least-heard tracks are automatically uncached first.

### Multi-Provider Word Lyrics, Transliteration & Cinema Stage
- **On-Demand Lyrics Provider Dropdown** — Pick `Auto (Best Sync)`, `Apple TTML` (`BetterLyrics`), `LastWave`, `LyricsPlus`, `NetEase` (`YRC`), `LRCLIB`, or `YouTube` directly from **Synced Lyrics** or the **Floating Lyrics** menu:
  - **BetterLyrics (Apple Music TTML)** pure-Rust `<p>` / `<span>` syllable parser
  - **LastWave** (`LastWaveLyricsAPI`) word & syllable-synced lyrics provider
  - **LyricsPlus** (`Apple` & `Musixmatch` word sync)
  - **NetEase Cloud Music** multi-candidate ranking across `YRC`, `KRC`, and `LRC`
  - **LRCLIB**, local `.lrc` sidecar files, embedded file lyrics tags, and YouTube Music plain lyrics fallback
- **Lyrics Transliteration (`Romanize`)** (`sources/translit.rs`) — Defaults to **Original** script with a one-click **Romanize** toggle across **Synced Lyrics**, **Now Playing**, and **Cinema Stage**. Runs offline phonetic converters for Korean Hangul, Japanese Kana, Hindi Devanagari, Cyrillic, and Arabic, plus context-aware Japanese Kanji / Chinese Hanzi romanization aligned to word-sync timestamps and cached for offline replays.
- **In-App Synced Lyrics & Floating Overlay** (`lyrics.html`) — Word-level sweep highlighting, click-any-line seek, live timing offset (`-0.25s` / `+0.25s`), refresh, persistent disk cache, and an always-on-top mini overlay with click-through lock.
- **Fullscreen Cinema Stage** (`CinemaStage.svelte`) — Four beat-reactive visual modes:
  - **Constellation** — Animated star-node lyric constellation on beat-reactive canvas
  - **Editorial** — Kinetic typographic phrase stage with spring scaling
  - **Messages** — iOS-style animated lyric chat bubbles
  - **Code IDE** (`codeLyrics.ts`) — 3D-tilted live-typed kinetic syntax-highlighted lyrics (`Python`, `TypeScript`, `Rust`) with compiler diagnostics/squiggles and auto drop-flip dark/light mode

### Discord Rich Presence & Screen Edge Glow
- **Native Zero-Dependency Discord IPC** (`discord_rpc.rs`) — Connects directly to the local Discord desktop pipe showing **Listening to Sonido** with **Idling** presence on launch/stop, song title, artist, synced start/end progress bar, track artwork, and YouTube Music / Spotify listen links, with toggles (`Progress Bar`, `Hide When Paused`, `Song Link Button`) in Settings.
- **Album Art Color Extraction & Edge Glow Overlay** (`colors.rs` + `glow.html`) — Extracts palette colors from active cover art and drives a transparent always-on-top click-through perimeter glow with customizable rim size, bloom blur, intensity, reactive modes (`Audio`, `Orbit`, `Spectrum`, `Breathe`), auto/custom 2-color palettes, and multi-monitor targeting.

### Built-In Signed Auto-Updater
- **Silent Startup Check & Settings Updater** (`tauri-plugin-updater` + `tauri-plugin-process`) — Automatically checks [`github.com/v01dSync/Sonido`](https://github.com/v01dSync/Sonido/releases) when Sonido opens (and on demand inside **Settings → Software Updates**), verifies signed updates against the embedded Minisign public key, shows download progress, installs, and relaunches cleanly.

---

## Roadmap

- [x] **Real-Time AutoEQ & Parametric DSP** — 64-bit Rust biquad PEQ/shelf filters, auto headroom preamp, 10-band rack, target presets, and EqualizerAPO/AutoEQ `.txt` import.
- [x] **YouTube Music & Spotify Account Sync + Unified Home** — Secure DPAPI-encrypted account sessions, link import, speed dial, taste-seeded mixes, and cross-provider Auto-Add (`∞`).
- [x] **Offline Downloads Library & Smart Eviction** — Repeat-listen auto-downloading, configurable storage/play limits, least-heard eviction, and offline Spotify + YTM playback.
- [x] **Discord Rich Presence, Lyrics Transliteration & LastWave + Code IDE Stage** — Native Discord IPC status, Original/Romanized word-synced lyrics, LastWave word/syllable sync, and multi-language Code IDE Cinema Stage.
- [x] **Automated Releases & Signed In-App Auto-Updater** — Windows NSIS/MSI installers, portable `.exe`, signed `latest.json` manifest via GitHub Actions, and automatic in-app updates.
- [ ] **Lossless Audio Streaming Integration** — Add true lossless stream resolution alongside honest bitrate/codec telemetry.
- [ ] **Persistent Custom Playlists & SQLite Library** — User-created local playlists and fast SQLite library indexing.
- [ ] **macOS / Linux Builds & Global Shortcuts** — Customizable global/in-app keyboard shortcuts and cross-platform desktop release installers.

*(Note: A standalone mobile app will be developed in a separate repository.)*

---

## Project Structure

```text
Sonido/
├── .github/workflows/
│   └── release.yml               # Automated Windows build, signing & GitHub Release workflow
├── .gitignore
├── LICENSE                       # GNU General Public License v3.0
├── index.html                    # Main player window entry
├── glow.html                     # Transparent ambient edge-glow overlay window
├── lyrics.html                   # Floating desktop synced-lyrics overlay window
├── package.json                  # Frontend scripts & Tauri v2 / Svelte 5 dependencies
├── src/                          # Svelte 5 + TypeScript frontend
│   ├── App.svelte                # Shell, navigation, discovery menu, lyrics, updater & dock
│   ├── app.css                   # Apple Liquid Glass dark/light & low-end CSS tokens
│   ├── lib/
│   │   ├── components/
│   │   │   ├── CinemaStage.svelte    # Constellation, Editorial, Messages & Code IDE stage
│   │   │   ├── HomeView.svelte       # Speed dial, taste recommendations & playlists
│   │   │   ├── NowPlayingView.svelte # Stage view with waveform scrubber & spectrum
│   │   │   ├── ProviderLogo.svelte   # YouTube Music & Spotify vector icons
│   │   │   ├── QueueView.svelte      # Active Queue, YTM, Spotify & Downloaded tabs
│   │   │   └── SettingsView.svelte   # Audio devices, AutoEQ, Accounts, Downloads, RPC & Updates
│   │   ├── codeLyrics.ts         # Multi-language kinetic syntax lyric builder (Py / TS / Rust)
│   │   ├── lyricsSync.ts         # Word/line sweep interpolation helpers
│   │   ├── playbackOrder.ts      # Shuffle, repeat modes & queue ordering helpers
│   │   ├── playerApi.ts          # Tauri command & IPC channel wrappers
│   │   └── types.ts              # Shared TypeScript interfaces
│   └── windows/
│       ├── glow/glow.ts          # Perimeter glow canvas renderer
│       └── lyrics/lyrics.ts      # Desktop overlay lyrics renderer
└── src-tauri/                    # Native Rust + Tauri v2 backend
    ├── Cargo.toml
    ├── tauri.conf.json           # Bundle & signed updater endpoint config
    ├── capabilities/
    │   └── default.json          # Window, dialog, updater & process permissions
    └── src/
        ├── lib.rs                # AppState, IPC commands & multi-window lifecycle
        ├── models.rs             # Serializable track, playback, downloads & lyrics models
        ├── discord_rpc.rs        # Pure-Rust Discord IPC Rich Presence manager
        ├── media_controls.rs     # OS media key integration (souvlaki)
        ├── metadata.rs           # Local file/folder scanning & tag parsing (lofty)
        ├── audio/
        │   ├── dsp.rs            # 64-bit Rust biquad EQ DSP & AutoEQ .txt parser
        │   ├── engine.rs         # Symphonia decoder + codec quality telemetry + cpal output
        │   └── fft.rs            # 1024-pt Hann FFT & beat/band analyzer
        ├── sources/
        │   ├── accounts.rs       # YTM & Spotify auth, playlist sync & taste recommendations
        │   ├── search.rs         # YouTube Music InnerTube & iTunes search
        │   ├── puller.rs         # Audio stream URL resolution + visitorData/403 fallback
        │   ├── cache.rs          # Sequential Range streaming, repeat-listen Downloads & eviction
        │   ├── lyrics.rs         # Multi-provider lyrics resolver (TTML, LastWave, LyricsPlus, NetEase, LRCLIB, YTM)
        │   └── translit.rs       # Offline phonetic & CJK lyrics transliteration engine
        └── visuals/
            ├── colors.rs         # Artwork palette extractor
            ├── glow_window.rs    # Always-on-top monitor glow overlay manager
            └── lyrics_window.rs  # Floating lyrics window manager
```

---

## Running Locally

### Prerequisites
- [Rust](https://www.rust-lang.org/tools/install) (stable toolchain)
- [Node.js](https://nodejs.org/) (v20+ / v22 recommended)
- [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS (on Windows: Microsoft Edge WebView2 & MSVC Build Tools)

### Development Setup

```powershell
# 1. Clone the repository
git clone https://github.com/v01dSync/Sonido.git
cd Sonido

# 2. Install frontend dependencies
npm install

# 3. Launch Sonido in development mode
npm run tauri dev
```

### Checks, Tests & Release Build

```powershell
# Frontend type-check
npm run check

# Production frontend bundle
npm run build

# Rust unit tests
cargo test --offline --manifest-path src-tauri/Cargo.toml

# Standalone Windows .exe & installer bundle
npm run tauri build
```

Pushing to `main` (or pushing a `v*` tag) triggers [release.yml](.github/workflows/release.yml) on GitHub Actions to run `npm run check`, `npm run build`, and `cargo test`, build the Windows portable `.exe` and NSIS/MSI installers, generate a signed `latest.json` updater manifest (when `TAURI_SIGNING_PRIVATE_KEY` is configured), and publish a [GitHub Release](https://github.com/v01dSync/Sonido/releases).

---

## License

Licensed under the [GNU General Public License v3.0](LICENSE).

---

<div align="center">

## 🎖️ Special Thanks

# [theogshinigami](https://github.com/theogshinigami)

**UI & Feature Auditor**

*Theogshinigami — UI/UX critic, feature shaper, and the reason Sonido looks and feels as good as it does.*
*The backbone of Sonido's visual quality.*

[![theogshinigami](https://img.shields.io/badge/UI%20%26%20Feature%20Auditor-theogshinigami-blueviolet?style=for-the-badge&logo=github)](https://github.com/theogshinigami)

</div>

---

<div align="center">
<sub>Built with Rust &bull; Tauri v2 &bull; Svelte 5 (Beta — PRs Closed)</sub>
</div>
