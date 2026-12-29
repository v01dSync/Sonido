# Sonido Changelog

## Latest Release

### Material 3 Duotone Horizon Stage & Dynamic Song-Color Theme
- Added the **Duotone Horizon** full-screen **Now Playing** stage for **Material 3 Expressive** (`Dark` & `Light`), featuring a two-tone duotone artist portrait, 18 GPU `scaleY` capsule EQ bars, bottom-left monumental album art, floating right-side GPU-gliding synced lyrics, animated **wavy seekbar** with vertical thumb, morphing squircle Play/Pause button, vertical left volume slider, fullscreen toggle, and `2.6 s` auto-hiding controls.
- Added **dynamic song-color Material 3 theming** (`m3Theme.ts`): both the **Duotone Horizon** stage and the entire **Material 3** app shell automatically adapt their tonal palette, accent, duotone print wash, and masked wavy seekbar color to the playing track's artwork colors (with safe olive-lime/sage fallback for monochrome or absent art).
- Kept **Liquid Glass** mode and its **Artist Backdrop Stage** untouched.

### Discord Rich Presence, Support & Docs
- Added a **Listen on Sonido** button (`https://github.com/v01dSync/Sonido`) to **Discord Rich Presence** alongside the YouTube Music / Spotify button, plus on local/demo tracks and Idle status (respecting **Show Buttons**).
- Added a **Support** card with a **Buy Me a Chai** button (`https://buymeachai.in/v01dsync`) at the bottom of **Settings**.
- Refreshed `README.md` with updated features, Buy Me a Chai badge & Support section, and new **Now Playing** and **Settings** screenshots.

## Previous Updates
- **Minor Update & Bug Fixes:** Fixed custom image/video backgrounds shifting left when **Background Blur** is set between `1%` and `100%`, and switched to smooth centered proportional overscaling (`1.000` → `1.200`).
- Full-screen **Now Playing** Artist Backdrop Stage (high-res artist portraits, mirrored gradient spectrum bars, 3 radial halo rings, GPU-gliding synced lyrics viewport, vertical volume slider, fullscreen toggle, `2.6 s` auto-hiding controls, and sample-accurate gapless/crossfade transition clock).
