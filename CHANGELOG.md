# Sonido Changelog

## Latest Release

### Dual UI Styles: Liquid Glass & Material 3 Expressive
- Added **both** UI styles inspired by `Sonido-Mobile` with **4 complete palettes** (**Dark / Light × Liquid Glass / Material 3**), keeping **Liquid Glass** as the default and preserving 100% of existing features.
- Added optical upper-left specular rim highlights in **Liquid Glass** mode and matte tonal, zero-blur surfaces (warm ochre Light / olive-lime Dark) in **Material 3** mode.
- Added **`Liquid Glass` | `Material 3`** segmented toggle in **Settings** plus an instant **`Glass` / `M3`** quick switch in the topbar.
- Updated **Now Playing** (album-tinted backdrop, Material 3 thick pill seekbar with vertical scrubber thumb, and squircle Play/Pause morph), **Home** (quick-access capsules), and **AutoEQ** (gold / warm ochre / olive-lime graph tokens).

### Performance & Reliability Optimizations
- Switched Now Playing waveform and spectrum bars to GPU-composited `scaleY` transforms (eliminating 60 Hz layout reflows) and skipped background Gaussian blur in **Material 3** mode.
- Added async image decoding and lazy loading across search/artwork lists plus `content-visibility: auto` on lyric lines.
- Improved lossless FLAC buffering (512 KB initial pre-buffer, continuous HTTP streaming `GET`, 10 s ring buffer), fixed unbuffered seek/lyric-click freezes (`WouldBlock` + 600 ms timeout + rollback), and isolated manual lyrics provider cache from `Auto`.

## Previous Updates
- Optional BYOK Lossless Audio (`/stream/lossless` FLAC & `/stream/aac` 320 kbps fallback, DPAPI-encrypted key, live quota bar, Preferred Audio Quality dropdown defaulting to **Highest Available**, gated `Muzo` lyrics option, offline lyrics priority **Syllable → Word → Line → Plain**, and LastWave syllable sync).
- Gapless Playback (ON by default), Equal-Power S-curve Crossfade (`1.0s–12.0s`), Loudness Normalization (`-16` / `-14` / `-11 dB`), and instant/prefetched lyrics switching with transition race fix.
