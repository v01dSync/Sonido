# Sonido Changelog

## Latest Release

### Minor Update & Bug Fixes
- Fixed custom image and video backgrounds shifting left with a gap on the right when **Background Blur** is set between `1%` and `100%` (kept `inset: 0; width: 100%; height: 100%` across all backdrop layers).
- Replaced the abrupt `1.08` blur zoom jump with smooth centered overscaling (`1.000` at `0%` → `1.002` at `1%` → `1.200` at `100%`) so edges blur cleanly without shifting the wallpaper.

## Previous Updates
- Full-screen **Now Playing** Artist Backdrop Stage (high-res artist portraits, mirrored gradient spectrum bars, 3 radial halo rings, GPU-gliding synced lyrics viewport, vertical volume slider, fullscreen toggle, `2.6 s` auto-hiding controls, and sample-accurate gapless/crossfade transition clock).
- Dual UI Styles (**Liquid Glass** default + **Material 3 Expressive** across 4 palettes), quick topbar switch, GPU `scaleY` visualizer optimizations, smooth lossless FLAC streaming with fail-fast unbuffered seek fix, and isolated manual lyrics cache.
