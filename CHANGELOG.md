# Sonido Changelog

## Latest Release

### Full-Screen Now Playing Stage & Smoothness Overhaul
- Replaced **Now Playing** with a full-screen **Artist Backdrop Stage** featuring high-res artist portraits (HD YouTube Music banner / Deezer `picture_xl` with crisp album cover fallback), mirrored top/bottom gradient spectrum bars, and 3 audio-reactive organic halo rings.
- Added right-aligned oversized synced lyrics with a **GPU-composited gliding viewport** (`translate3d`), vertical fade mask, and instant snap on track change (eliminating popping and scroll stutter).
- Added left vertical **Volume** slider, **Fullscreen** toggle, exit `X` / `Esc`, bottom-left readability scrim, and **2.6 s auto-hiding controls** on mouse idle.
- Eliminated 60 Hz canvas and seekbar layout reflows (`ResizeObserver` geometry cache, cached gradient, batched spectrum path fill, precomputed ring tables, GPU `scaleX`/`translate3d` seekbar), scoped `will-change` off inactive lyric lines, and lightened live backdrop blurs.
- Fixed gapless/crossfade early lyrics start with a sample-accurate frame-boundary transition clock (`PendingTransition`).

## Previous Updates
- Dual UI Styles (**Liquid Glass** default + **Material 3 Expressive** across 4 palettes), quick topbar switch, GPU `scaleY` visualizer optimizations, smooth lossless FLAC streaming with fail-fast unbuffered seek fix, and isolated manual lyrics cache.
- Optional BYOK Lossless Audio (`/stream/lossless` FLAC & `/stream/aac` 320 kbps fallback, DPAPI-encrypted key, live quota bar, Preferred Audio Quality dropdown defaulting to **Highest Available**, gated `Muzo` lyrics option, offline lyrics priority **Syllable → Word → Line → Plain**, and LastWave syllable sync).
