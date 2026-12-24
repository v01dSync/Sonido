<div align="center">

<img src="docs/banner.png" alt="Sonido Desktop Banner" width="100%" style="border-radius: 16px;" />

<h1>Sonido</h1>

**Native desktop music client built with Rust, Tauri v2, and Svelte 5 — crafted with an Apple Liquid Glass interface.**

<p align="center">
  <img src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Tauri_v2-24C8D8?style=for-the-badge&logo=tauri&logoColor=white" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Svelte_5-FF3E00?style=for-the-badge&logo=svelte&logoColor=white" alt="Svelte 5" />
  <img src="https://img.shields.io/badge/Platform-Windows-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Platform Windows" />
  <img src="https://img.shields.io/badge/Status-Beta%20%7C%20PRs%20%26%20Issues%20Closed-EAB308?style=for-the-badge" alt="Beta Status" />
  <a href="https://github.com/v01dSync/Sonido/releases"><img src="https://img.shields.io/github/v/release/v01dSync/Sonido?style=for-the-badge&color=brightgreen" alt="Latest Release" /></a>
</p>

</div>

---

> [!IMPORTANT]
> **Beta Notice:** Sonido is currently in active **Beta** development. Please **do not open Pull Requests or Issues** while the project is in Beta.

---

## Overview

Sonido is a fast, native desktop music player built with **Rust**, **Tauri v2**, and **Svelte 5** for Windows. It pairs high-fidelity native audio playback and 64-bit real-time DSP with an adaptive **Apple Liquid Glass** interface that reacts dynamically to your music.

Designed for both everyday listening and audiophile tuning, Sonido brings together YouTube Music and Spotify integration, smart queue continuation, repeat-listen offline downloads, a 10-band AutoEQ parametric equalizer, word-by-word synchronized lyrics with transliteration, Cinema Stage visualizers, ambient edge glow, and Discord Rich Presence in one lightweight native app.

---

## Showcase

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/home.png" alt="Sonido Home & Speed Dial" width="100%" />
      <br /><sub><strong>Home &amp; Speed Dial</strong> — Unified recommendations, mood pills, and floating frosted player dock</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/now-playing.png" alt="Sonido Now Playing" width="100%" />
      <br /><sub><strong>Now Playing</strong> — Interactive waveform scrubber, live spectrum strip, and real-time audio telemetry</sub>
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
- Native multi-format local playback (`MP3`, `FLAC`, `M4A`, `AAC`, `OGG`, `WAV`, `ALAC`)
- Background-resilient Windows real-time audio priority & larger ring-buffer headroom
- Smart **Auto-Add (`∞`)** continuation blending official studio audio
- Native **Shuffle** and **Repeat (`Off` / `All` / `One`)** modes
- Repeat-listen auto-downloading & manual **Downloads** for offline playback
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
- Word- and syllable-level synced lyrics with multi-provider switching
- One-click **Romanize** transliteration (offline phonetic & CJK support)
- Click-any-line seek, live timing offset (`-0.25s` / `+0.25s`), and `.lrc` support
- Always-on-top floating desktop lyrics overlay with click-through lock
- Fullscreen **Cinema Stage** (`Constellation`, `Editorial`, `Messages`, and `Code IDE`)

</td>
    <td width="50%" valign="top">

#### Library & Accounts
- **YouTube Music** account sync for playlists, liked songs, and quick picks
- **Spotify** integration + direct playlist, album, and track link import
- Blended cross-provider **Home** speed dial & taste recommendations
- Configurable offline storage cap with automatic least-heard cleanup
- Unified **Discover** search with source filtering and quick queue actions

</td>
  </tr>
  <tr>
    <td width="50%" valign="top">

#### Social & Presence
- Built-in **Discord Rich Presence** with live song title, artist, album art, and progress timer
- Idle status on launch with configurable pause visibility and song link toggles
- In-app signed software updates directly from **Settings**

</td>
    <td width="50%" valign="top">

#### Interface
- Smoked obsidian **Dark** and pearlescent **Light** Liquid Glass themes
- Album-art palette extraction & ambient background glow
- Customizable screen **Edge Glow** perimeter overlay with multi-monitor support
- **Low-End Smooth Mode** to conserve GPU/CPU on lighter systems
- Collapsible minimal icon sidebar & floating pill dock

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

### Special Thanks

**[theogshinigami](https://github.com/theogshinigami)** — *UI &amp; Feature Auditor*

<sub>Built with Rust &bull; Tauri v2 &bull; Svelte 5 &bull; Beta (PRs &amp; Issues Closed)</sub>

</div>
