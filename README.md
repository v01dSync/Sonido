<div align="center">

<img src="docs/banner.png" alt="Sonido Desktop Banner" width="100%" style="border-radius: 16px;" />

<h1>Sonido</h1>

**Native desktop music client built with Rust, Tauri v2, and Svelte 5 — featuring dual Apple Liquid Glass & Material 3 Expressive interfaces.**

<p align="center">
  <img src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Tauri_v2-24C8D8?style=for-the-badge&logo=tauri&logoColor=white" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Svelte_5-FF3E00?style=for-the-badge&logo=svelte&logoColor=white" alt="Svelte 5" />
  <img src="https://img.shields.io/badge/Platform-Windows-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Platform Windows" />
  <img src="https://img.shields.io/badge/Status-Beta%20%7C%20PRs%20%26%20Issues%20Closed-EAB308?style=for-the-badge" alt="Beta Status" />
  <a href="https://github.com/v01dSync/Sonido/releases"><img src="https://img.shields.io/github/v/release/v01dSync/Sonido?style=for-the-badge&color=brightgreen" alt="Latest Release" /></a>
  <a href="https://buymeachai.in/v01dsync"><img src="https://img.shields.io/badge/Buy_Me_a_Chai-FF813F?style=for-the-badge&logo=buymeacoffee&logoColor=white" alt="Buy Me a Chai" /></a>
</p>

</div>

---

> [!IMPORTANT]
> **Beta Notice:** Sonido is currently in active **Beta** development. Please **do not open Pull Requests or Issues** while the project is in Beta.

---

## Overview

Sonido is a fast, native desktop music player built with **Rust**, **Tauri v2**, and **Svelte 5** for Windows. It pairs high-fidelity native audio playback and 64-bit real-time DSP with **two complete UI styles** — **Apple Liquid Glass** (default) and **Material 3 Expressive** with **dynamic song-color theming** across both Dark and Light modes.

Designed for both everyday listening and audiophile tuning, Sonido brings together YouTube Music and Spotify integration with **two-way playlist creation & sync** (plus mixed **Local** playlists), optional BYOK lossless FLAC streaming, gapless playback with equal-power crossfade & loudness normalization, smart queue continuation with drag-and-drop reordering, repeat-listen offline downloads with cached synced lyrics, a 10-band AutoEQ parametric equalizer, multi-provider word/syllable-synced lyrics with transliteration, Cinema Stage visualizers, custom image/GIF/video wallpapers, multi-monitor ambient edge glow, a **Windows system tray icon & compact always-on-top mini-player**, and Discord Rich Presence in one lightweight native app.

---

## Showcase

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/now-playing.png" alt="Sonido Now Playing — Artist Backdrop Stage" width="100%" />
      <br /><sub><strong>Now Playing (Liquid Glass · Artist Stage)</strong> — High-res artist portrait, mirrored spectrum bars, halo rings, YTM Premium 259 kbps telemetry, and feathered song-color Hindi/Indic word-glow lyrics</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/now-playing-m3.png" alt="Sonido Now Playing — Material 3 Duotone Horizon" width="100%" />
      <br /><sub><strong>Now Playing (Material 3 · Duotone Horizon)</strong> — Two-tone duotone portrait, 18 capsule EQ bars, wavy seekbar, and dynamic song-color theming</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/home.png" alt="Sonido Home & Speed Dial" width="100%" />
      <br /><sub><strong>Home &amp; Speed Dial</strong> — Unified recommendations, mood pills, and floating frosted player dock</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/settings.png" alt="Sonido Settings & Customization" width="100%" />
      <br /><sub><strong>Settings &amp; Customization</strong> — Liquid Glass / Material 3 switch, custom image/GIF/video wallpapers, blur slider, and multi-monitor Edge Glow</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/lyrics.png" alt="Sonido Synced Lyrics" width="100%" />
      <br /><sub><strong>Word-Synced Lyrics</strong> — Syllable sweep highlighting, provider selector, and romanization</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/cinema-messages.png" alt="Sonido Cinema Stage — Messages" width="100%" />
      <br /><sub><strong>Cinema Stage (Messages)</strong> — Animated chat bubbles &amp; music cards synced to the track</sub>
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center">
      <img src="docs/screenshots/cinema-code.png" alt="Sonido Cinema Stage — Code IDE" width="52%" />
      <br /><sub><strong>Cinema Stage (Code IDE)</strong> — 3D kinetic syntax-highlighted lyrics mode</sub>
    </td>
  </tr>
</table>

---

## Features

<table>
  <tr>
    <td width="50%" valign="top">

#### Playback
- Stream tracks on demand with zero ads and full seek support
- Optional BYOK lossless FLAC &amp; 320 kbps AAC streaming with Preferred Audio Quality selector
- **Gapless Playback** (sample-accurate transition clock), **Equal-Power Crossfade** (`1–12s`), and **Loudness Normalization**
- Native multi-format local playback (`MP3`, `FLAC`, `M4A`, `AAC`, `OGG`, `WAV`, `ALAC`)
- Background-resilient Windows real-time audio priority &amp; larger ring-buffer headroom
- Smart **Auto-Add (`∞`)** continuation, **Shuffle**, **Repeat (`Off` / `All` / `One`)**, **drag-and-drop queue reordering** (`⋮⋮` handle &amp; `Alt+↑/↓`), and queue management
- **Windows system tray icon** (Show/Hide, Play/Pause, Next, Previous, Mini-Player, Close-to-Tray toggle, Quit) &amp; compact always-on-top **Mini-Player** mode
- Verified **YTM Premium 256 kbps (`itag 141`)** streaming &amp; quality-aware caching/refreshing
- Repeat-listen auto-downloading &amp; offline downloads with priority lyrics caching (**Syllable → Word → Line → Plain**)
- Drag-and-drop files/folders and system media key controls

</td>
    <td width="50%" valign="top">

#### Audio
- 64-bit floating-point real-time DSP engine in Rust
- 10-band Parametric Equalizer, target presets & AutoEQ `.txt` import
- Automatic headroom preamp compensation
- Real-time codec, sample-rate, and bit-depth telemetry
- Runtime output device switching
- 60 Hz real-time FFT spectrum & beat onset analysis

</td>
  </tr>
  <tr>
    <td width="50%" valign="top">

#### Lyrics & Cinema Stage
- **Multi-provider word- &amp; syllable-synced lyrics** (**LRC Red TTML**, **PaxSenix Apple TTML**, **BetterLyrics**, **KuGou Syllable KRC**, **LyricsPlus**, **SimpMusic**, **QQ Music**, **LastWave**, **NetEase YRC**, **LRCLIB**, **YouTube Music**, plus optional **Musixmatch Richsync**) with strict edition &amp; duration matching
- Feathered song-color word glow, one-click **Romanize** transliteration &amp; matra-safe Devanagari/Indic/CJK rendering
- Continuous fluid word-lift &amp; wobble sweep (including proportional word sweep for line-synced tracks)
- Click-any-line seek, live timing offset (`-0.25s` / `+0.25s`, **auto-resets on song change**), and `.lrc` support
- Compact **Now Playing Settings popover** (frosted glassmorphic in **Liquid Glass**, dynamic song-color in **Material 3**) with drawer-style provider picker
- Always-on-top floating desktop lyrics overlay with click-through lock
- Fullscreen **Cinema Stage** (`Constellation`, `Editorial`, `Messages`, and `Code IDE`)

</td>
    <td width="50%" valign="top">

#### Library & Accounts
- **Create &amp; Sync Playlists** across **Local** (offline mix with rename/delete), **YouTube Music**, and **Spotify** (with automatic cross-service track matching, rootlist syncing &amp; `spclient` fallback)
- **Add to Playlist (`+`)** from Queue, Search, Downloads, and Playlists, plus remove-track support
- **YouTube Music** account sync for playlists, liked songs, and quick picks
- **Spotify** integration with silent web-session token refresh + direct playlist, album, and track link import
- Blended cross-provider **Home** speed dial &amp; taste recommendations with **Refresh Discover** button
- Multi-provider **Discover** search (**YouTube Music All + Songs**, **JioSaavn**, **iTunes**) with original-first ranking &amp; official studio audio (`ATV`) matching
- Configurable offline storage cap with automatic least-heard cleanup

</td>
  </tr>
  <tr>
    <td width="50%" valign="top">

#### Social & Presence
- Built-in **Discord Rich Presence** with live song title, artist, album art, progress timer, and **Listen on Sonido** + source link buttons
- Idle status on launch with configurable pause visibility and button toggles
- In-app signed software updates directly from **Settings** with changelog popup

</td>
    <td width="50%" valign="top">

#### Interface
- Dual UI styles: **Liquid Glass** (default) &amp; **Material 3 Expressive** across **Dark** &amp; **Light** modes
- **Dynamic song-color theming** in Material 3 mode (adapts the entire app shell &amp; Now Playing to album art)
- Fullscreen **Artist Backdrop Stage** (Liquid Glass) &amp; **Duotone Horizon** (Material 3) with wavy seekbar, capsule EQ bars, vertical volume slider, and auto-hiding controls
- Custom **image, GIF, and looping video (`.mp4`/`.webm`)** backgrounds with proportional blur control (`0–100%`)
- Multi-monitor **Edge Glow** perimeter overlay (Follow App / All / Specific Monitor)
- **Low-End Smooth Mode** &amp; automatic **Windows 10 / 11** compositor tuning (plus fluid inertial scrolling &amp; **`F`** Now Playing fullscreen shortcut)
- Collapsible minimal icon sidebar &amp; floating pill dock

</td>
  </tr>
</table>

---

## Getting Started

### Installation

| Channel | Source | Compatibility |
|:---|:---|:---|
| **Windows** | [GitHub Releases](https://github.com/v01dSync/Sonido/releases) | Windows 10 &amp; 11 (`.exe` / `.msi` / portable) |

### Quick Setup

1. Download and launch the installer or portable build from [Releases](https://github.com/v01dSync/Sonido/releases).
2. *(Optional)* Open **Settings** to:
   - Connect your **YouTube Music** or **Spotify** account (or import a playlist link).
   - Tune **Equalizer & AutoEQ** presets or choose a specific audio output device.
   - Configure **Downloads & Offline** limits, **Edge Glow**, **Floating Lyrics**, and **Discord Rich Presence**.
3. Pick a track from **Home** or **Discover** and enjoy.

---

## Building from Source

### Prerequisites
- **Rust:** Stable toolchain via [rustup](https://rustup.rs/)
- **Node.js:** v20+ / v22 via [nodejs.org](https://nodejs.org/)
- **System Dependencies:** Microsoft Edge WebView2 &amp; Visual Studio C++ Build Tools (Windows)

```powershell
# Clone the repository
git clone https://github.com/v01dSync/Sonido.git
cd Sonido

# Install frontend dependencies
npm install

# Build release bundle
npm run tauri build
```

> [!TIP]
> For local development with hot reload, run `npm run tauri dev`.

---

## Support

If you enjoy using Sonido and want to support ongoing development, you can buy me a chai:

<a href="https://buymeachai.in/v01dsync">
  <img src="https://img.shields.io/badge/Buy_Me_a_Chai-buymeachai.in%2Fv01dsync-FF813F?style=for-the-badge&logo=buymeacoffee&logoColor=white" alt="Buy Me a Chai" />
</a>

---

## Acknowledgements

Sonido is built on top of great open-source foundations:

- **[Tauri](https://v2.tauri.app/)** — Rust-powered desktop application framework
- **[Svelte](https://svelte.dev/)** — Reactive compiled frontend UI framework
- **[Symphonia](https://github.com/pdeljanov/Symphonia)** — Pure-Rust audio decoding &amp; container demuxing
- **[cpal](https://github.com/RustAudio/cpal)** — Cross-platform low-level audio I/O
- **[LRCLIB](https://lrclib.net/)** — Synchronized lyrics database

---

## License & Disclaimer

Licensed under the [Sonido Source-Available License](LICENSE) (**All Rights Reserved**). See [CONTRIBUTING.md](CONTRIBUTING.md) for Beta collaborator & Pull Request terms.

Sonido is a non-commercial desktop client developed for personal and educational use.

- **No Affiliation:** Not affiliated with, endorsed by, or associated with Google LLC, YouTube, YouTube Music, Spotify, Apple Inc., or Discord Inc.
- **Content Delivery:** Sonido does not host or distribute media files on private servers; streams and metadata are resolved directly from public sources.
- **Trademarks:** All product names, logos, and trademarks belong to their respective owners.

---

<div align="center">

### Contributors

<a href="https://github.com/v01dSync/Sonido/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=v01dSync/Sonido" alt="Sonido Contributors" />
</a>

<sub>Automatically updated with everyone who contributes to Sonido &bull; Built with Rust &bull; Tauri v2 &bull; Svelte 5 &bull; Beta (PRs &amp; Issues Closed)</sub>

</div>
