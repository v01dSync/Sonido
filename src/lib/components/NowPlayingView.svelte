<script lang="ts">
  import { onMount } from "svelte";
  import { findActiveLineIndex, wordSweepProgress } from "../lyricsSync";
  import { buildDuotoneCssVars, deriveM3SongPalette } from "../m3Theme";
  import type { ColorPalette, LyricsConfig, LyricsTrack, TrackInfo } from "../types";
  import type { RepeatMode } from "../playbackOrder";

  interface LyricsProviderOption {
    id: string;
    label: string;
  }

  interface Props {
    currentTrack: TrackInfo | null;
    coverUrl: string;
    artistArtUrl?: string | null;
    sonidoLogo: string;
    palette: ColorPalette;
    isPlaying: boolean;
    isBuffering: boolean;
    positionMs: number;
    durationMs: number;
    sampleRate: number;
    audioQuality: string | null;
    subBass: number;
    bass: number;
    mid: number;
    high: number;
    beat: number;
    spectrum: number[];
    lyrics: LyricsTrack | null;
    activeLyricText: string;
    offsetMs?: number;
    lyricsConfig?: LyricsConfig;
    lyricsProviders?: readonly LyricsProviderOption[];
    romanizeEnabled?: boolean;
    hasRomanized?: boolean;
    isRefreshingLyrics?: boolean;
    lowEndMode: boolean;
    uiStyle?: "glass" | "solid";
    paused?: boolean;
    isFullscreen?: boolean;
    shuffleEnabled: boolean;
    repeatMode: RepeatMode;
    autoQueueEnabled: boolean;
    onTogglePlay: () => void;
    onPrev: () => void;
    onNext: () => void;
    onStop: () => void;
    onToggleShuffle: () => void;
    onCycleRepeat: () => void;
    onToggleAutoQueue: () => void;
    onSeekCommitMs: (ms: number) => void;
    volume: number;
    onVolumeChange: (val: number) => void;
    onOffsetDelta?: (deltaMs: number) => void;
    onResetOffset?: () => void;
    onToggleRomanize?: () => void;
    onSelectLyricsProvider?: (providerId: string) => void;
    onRefreshLyrics?: () => void;
    onOpenLyrics: () => void;
    onOpenCinemaStage: () => void;
    onToggleFullscreen?: () => void;
    onExit?: () => void;
    formatMs: (ms: number) => string;
  }

  let {
    currentTrack,
    coverUrl,
    artistArtUrl = null,
    sonidoLogo,
    palette,
    isPlaying,
    isBuffering,
    positionMs,
    durationMs,
    sampleRate,
    audioQuality,
    bass,
    mid,
    high,
    beat,
    spectrum,
    lyrics,
    offsetMs = 0,
    lyricsConfig,
    lyricsProviders = [],
    romanizeEnabled = false,
    hasRomanized = false,
    isRefreshingLyrics = false,
    lowEndMode,
    uiStyle = "glass",
    paused = false,
    isFullscreen = false,
    shuffleEnabled,
    repeatMode,
    autoQueueEnabled,
    onTogglePlay,
    onPrev,
    onNext,
    onStop,
    onToggleShuffle,
    onCycleRepeat,
    onToggleAutoQueue,
    onSeekCommitMs,
    volume,
    onVolumeChange,
    onOffsetDelta,
    onResetOffset,
    onToggleRomanize,
    onSelectLyricsProvider,
    onRefreshLyrics,
    onOpenLyrics,
    onOpenCinemaStage,
    onToggleFullscreen,
    onExit,
    formatMs,
  }: Props = $props();

  const isDuotone = $derived(uiStyle === "solid");
  const songM3Palette = $derived(deriveM3SongPalette(palette.hexes));
  const duotoneVars = $derived(
    isDuotone ? buildDuotoneCssVars(songM3Palette) : "",
  );
  const stageVars = $derived(
    isDuotone
      ? duotoneVars
      : `--lg-accent: ${songM3Palette.dark.accent}; --lg-glow: ${songM3Palette.dark.accent}; --lg-glow-soft: ${songM3Palette.dark.tint1};`,
  );

  interface DisplayWord {
    text: string;
    startMs: number;
    endMs: number;
  }

  function effectiveWordsForLine(line: { text: string; startMs: number; endMs: number; words: DisplayWord[] }): DisplayWord[] {
    if (line.words.length > 0) return line.words;
    const tokens = line.text.trim().split(/\s+/).filter(Boolean);
    if (tokens.length === 0) return [];
    const span = Math.max(400, line.endMs - line.startMs);
    const weights = tokens.map((t) => Math.max(2, t.length));
    const totalWeight = weights.reduce((a, b) => a + b, 0);
    let cursor = line.startMs;
    return tokens.map((text, idx) => {
      const slice = (weights[idx] / totalWeight) * span;
      const startMs = cursor;
      const endMs = idx === tokens.length - 1 ? line.startMs + span : cursor + slice;
      cursor = endMs;
      return { text, startMs, endMs };
    });
  }

  function wordMotionEnvelope(progress: number): number {
    if (progress <= 0.001 || progress >= 0.999) return 0;
    // Smooth cosine ease-in over first 22%, full float in middle, smooth ease-out over last 28%
    if (progress < 0.22) {
      const t = progress / 0.22;
      return 0.5 - 0.5 * Math.cos(t * Math.PI);
    }
    if (progress > 0.72) {
      const t = (1 - progress) / 0.28;
      return 0.5 - 0.5 * Math.cos(t * Math.PI);
    }
    return 1;
  }

  function sweepStyle(progress: number, posMs: number, wordIdx: number): string {
    if (progress <= 0.001) {
      return "--wp-a: 0%; --wp-b: 0%; --wp-c: 0%; --mask-a: 0%; --mask-b: 0%; --glow-op: 0; transform: translate3d(0, 0, 0) scale(1) rotate(0deg);";
    }
    if (progress >= 0.999) {
      return "--wp-a: 100%; --wp-b: 100%; --wp-c: 100%; --mask-a: 100%; --mask-b: 100%; --glow-op: 0.42; transform: translate3d(0, 0, 0) scale(1) rotate(0deg);";
    }
    const p = progress * 100;
    // Soft feathered leading edge so the glow never cuts sharply or lights the end early
    const a = Math.max(0, p - 10);
    const c = Math.min(100, p + 6);
    const maskA = Math.max(0, p - 14);
    const maskB = Math.min(100, p + 8);
    const env = wordMotionEnvelope(progress);
    const glowOp = 0.4 + env * 0.6;

    if (lowEndMode) {
      const liftY = -2.2 * env;
      const sc = 1 + 0.03 * env;
      return `--wp-a: ${a.toFixed(1)}%; --wp-b: ${p.toFixed(1)}%; --wp-c: ${c.toFixed(1)}%; --mask-a: 0%; --mask-b: 0%; --glow-op: 0; transform: translate3d(0, ${liftY.toFixed(2)}px, 0) scale(${sc.toFixed(3)});`;
    }

    // Continuous fluid float + sway multiplied by smooth ease-in/ease-out envelope (zero snap!)
    const phase = posMs * 0.0062 + wordIdx * 1.15;
    const swayDeg = Math.sin(phase) * 1.45 * env;
    const bobPx = (-6.0 + Math.cos(phase * 1.35) * 1.15) * env;
    const sc = 1 + (0.09 + Math.sin(phase * 0.9) * 0.015) * env;
    return `--wp-a: ${a.toFixed(1)}%; --wp-b: ${p.toFixed(1)}%; --wp-c: ${c.toFixed(1)}%; --mask-a: ${maskA.toFixed(1)}%; --mask-b: ${maskB.toFixed(1)}%; --glow-op: ${glowOp.toFixed(2)}; transform: translate3d(0, ${bobPx.toFixed(2)}px, 0) scale(${sc.toFixed(3)}) rotate(${swayDeg.toFixed(2)}deg);`;
  }

  const DUOTONE_BAR_COUNT = 18;
  const DUOTONE_BAR_INDICES = Array.from({ length: DUOTONE_BAR_COUNT }, (_, i) => i);
  let duotoneBarEls: (HTMLSpanElement | null)[] = new Array(DUOTONE_BAR_COUNT).fill(null);

  let stageEl = $state<HTMLElement | null>(null);
  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let artBoxEl = $state<HTMLDivElement | null>(null);
  let lyricsViewportEl = $state<HTMLDivElement | null>(null);
  let lyricsTrackEl = $state<HTMLDivElement | null>(null);
  let lyricsOffsetY = $state(0);
  let lyricsSnap = $state(false);
  let lastTrackIdForLyrics: string | null = null;
  let lastGlidedIdx = -2;
  let snapRaf1 = 0;
  let snapRaf2 = 0;

  let controlsVisible = $state(true);
  let settingsOpen = $state(false);
  let providerMenuOpen = $state(false);
  let hideTimer = 0;
  let prevNonZeroVolume = 0.8;
  let isSeekingBar = $state(false);
  let seekDraftMs = $state(0);

  $effect(() => {
    if (volume > 0.02) prevNonZeroVolume = volume;
  });

  function revealControls() {
    controlsVisible = true;
    if (hideTimer) window.clearTimeout(hideTimer);
    hideTimer = window.setTimeout(() => {
      if (isPlaying && !isSeekingBar && !settingsOpen) {
        controlsVisible = false;
      }
    }, 2600);
  }

  $effect(() => {
    if (!isPlaying || settingsOpen) {
      controlsVisible = true;
      if (hideTimer) window.clearTimeout(hideTimer);
    } else {
      revealControls();
    }
  });

  function toggleSettingsDrawer() {
    settingsOpen = !settingsOpen;
    if (!settingsOpen) {
      providerMenuOpen = false;
    }
    if (settingsOpen) {
      controlsVisible = true;
      if (hideTimer) window.clearTimeout(hideTimer);
    } else {
      revealControls();
    }
  }

  function toggleMute() {
    if (volume <= 0.01) {
      onVolumeChange(prevNonZeroVolume > 0.02 ? prevNonZeroVolume : 0.8);
    } else {
      onVolumeChange(0);
    }
  }

  const backdropSrc = $derived(artistArtUrl || coverUrl || sonidoLogo);
  const usingArtistPortrait = $derived(Boolean(artistArtUrl));
  const effPosMs = $derived(Math.max(0, positionMs + 80 - offsetMs));
  const displayPosMs = $derived(isSeekingBar ? seekDraftMs : positionMs);
  const progressRatio = $derived(durationMs > 0 ? Math.min(1, Math.max(0, displayPosMs / durationMs)) : 0);

  const lyricLines = $derived(lyrics?.lines ?? []);
  const activeIdx = $derived.by(() => {
    if (!lyrics || lyrics.syncMode === "plain" || lyrics.syncMode === "none") return -1;
    return findActiveLineIndex(lyricLines, effPosMs);
  });

  // Smooth GPU-composited scroll glide whenever the active lyric line changes (zero DOM popping!)
  $effect(() => {
    const vp = lyricsViewportEl;
    const track = lyricsTrackEl;
    const tid = lyrics?.trackId ?? null;
    const idx = activeIdx;
    if (!vp || !track || lyricLines.length === 0) {
      lyricsOffsetY = 0;
      lastGlidedIdx = -2;
      lastTrackIdForLyrics = tid;
      return;
    }
    if (tid !== lastTrackIdForLyrics) {
      lastTrackIdForLyrics = tid;
      lastGlidedIdx = -2;
      lyricsSnap = true;
      if (snapRaf1) cancelAnimationFrame(snapRaf1);
      if (snapRaf2) cancelAnimationFrame(snapRaf2);
      snapRaf1 = requestAnimationFrame(() => {
        snapRaf1 = 0;
        snapRaf2 = requestAnimationFrame(() => {
          snapRaf2 = 0;
          lyricsSnap = false;
        });
      });
    }
    if (idx === lastGlidedIdx) return;
    lastGlidedIdx = idx;
    const targetIdx = idx >= 0 ? idx : 0;
    const lineEl = track.querySelector<HTMLElement>(`[data-np-line="${targetIdx}"]`);
    if (lineEl) {
      const center = vp.clientHeight * 0.46;
      const lineCenter = lineEl.offsetTop + lineEl.offsetHeight * 0.5;
      lyricsOffsetY = center - lineCenter;
    }
  });

  const isInterlude = $derived.by(() => {
    if (!lyrics || lyrics.syncMode === "plain" || lyrics.syncMode === "none") return false;
    if (activeIdx < 0 && lyricLines.length > 0 && effPosMs < lyricLines[0].startMs) return true;
    const cur = lyricLines[activeIdx];
    return Boolean(cur && cur.text.trim() === "•••");
  });

  // Keep live palette & playback refs updated without tearing down the rAF loop
  const gradKey = $derived(`${palette.hexes[0] ?? ""}|${palette.hexes[1] ?? ""}|${palette.hexes[2] ?? ""}`);

  function handleSeekClick(e: MouseEvent) {
    if (!durationMs) return;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    onSeekCommitMs(Math.round(ratio * durationMs));
    revealControls();
  }

  // Silky 60 Hz Canvas renderer: ZERO per-frame DOM/layout reads (cached via ResizeObserver),
  // batched single-path spectrum fills, cached CanvasGradient, and precomputed ring angles.
  onMount(() => {
    let rafId = 0;
    let disposed = false;
    let lastDraw = 0;
    const BAR_COUNT = 96;
    const smoothBars = new Float32Array(BAR_COUNT);
    const barNorms = new Float32Array(BAR_COUNT);
    const barBassCurves = new Float32Array(BAR_COUNT);
    for (let i = 0; i < BAR_COUNT; i++) {
      const norm = Math.abs((i + 0.5) / BAR_COUNT - 0.5) * 2;
      barNorms[i] = norm;
      barBassCurves[i] = Math.pow(Math.max(0, 1 - norm * 0.88), 1.35);
    }

    const RING_STEPS = 72;
    const ringAngles = new Float32Array(RING_STEPS + 1);
    const ringCos = new Float32Array(RING_STEPS + 1);
    const ringSin = new Float32Array(RING_STEPS + 1);
    const ringSin2 = new Float32Array(RING_STEPS + 1);
    for (let i = 0; i <= RING_STEPS; i++) {
      const a = (i / RING_STEPS) * Math.PI * 2;
      ringAngles[i] = a;
      ringCos[i] = Math.cos(a);
      ringSin[i] = Math.sin(a);
      ringSin2[i] = Math.sin(a * 2) * 0.5 + 0.5;
    }

    let smoothBass = 0;
    let smoothMid = 0;
    let smoothHigh = 0;
    let smoothBeat = 0;
    let phase = 0;

    // Cached geometry updated strictly by ResizeObserver (never inside 60 Hz draw loop!)
    let stageW = 0;
    let stageH = 0;
    let artCx = 0;
    let artCy = 0;
    let artBaseR = 0;
    let cachedGrad: CanvasGradient | null = null;
    let cachedGradKey = "";
    let cachedGradW = 0;

    const DUO_SMOOTH = new Float32Array(DUOTONE_BAR_COUNT);
    const DUO_CURVE = new Float32Array(DUOTONE_BAR_COUNT);
    for (let i = 0; i < DUOTONE_BAR_COUNT; i++) {
      const dist = Math.abs((i + 0.5) / DUOTONE_BAR_COUNT - 0.5) * 2;
      DUO_CURVE[i] = 0.55 + 0.45 * (1 - dist * 0.8);
    }

    const measure = () => {
      const stage = stageEl;
      if (!stage) return;
      const w = Math.max(1, Math.round(stage.clientWidth));
      const h = Math.max(1, Math.round(stage.clientHeight));
      stageW = w;
      stageH = h;
      const canvas = canvasEl;
      if (canvas) {
        const dpr = Math.min(2, window.devicePixelRatio || 1);
        if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
          canvas.width = Math.round(w * dpr);
          canvas.height = Math.round(h * dpr);
          cachedGrad = null;
        }
      }
      if (artBoxEl) {
        const sr = stage.getBoundingClientRect();
        const ar = artBoxEl.getBoundingClientRect();
        // Use offset-independent center without beat scale skew
        artCx = ar.left - sr.left + ar.width * 0.5;
        artCy = ar.top - sr.top + ar.height * 0.5;
        artBaseR = Math.max(artBoxEl.offsetWidth, artBoxEl.offsetHeight) * 0.56;
      }
      // Recenter lyrics cleanly on resize
      if (lyricsViewportEl && lyricsTrackEl) {
        const targetIdx = activeIdx >= 0 ? activeIdx : 0;
        const lineEl = lyricsTrackEl.querySelector<HTMLElement>(`[data-np-line="${targetIdx}"]`);
        if (lineEl) {
          lyricsOffsetY =
            lyricsViewportEl.clientHeight * 0.46 - (lineEl.offsetTop + lineEl.offsetHeight * 0.5);
        }
      }
    };

    const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(measure) : null;
    if (ro && stageEl) ro.observe(stageEl);
    if (ro && artBoxEl) ro.observe(artBoxEl);
    window.addEventListener("resize", measure);
    measure();

    const draw = (now: number) => {
      if (disposed) return;
      rafId = requestAnimationFrame(draw);

      if (paused || stageW === 0 || stageH === 0) return;
      const minInterval = lowEndMode ? 33 : 15;
      if (now - lastDraw < minInterval) return;
      lastDraw = now;

      const activePlay = isPlaying && !paused;
      const atk = activePlay ? 0.28 : 0.08;
      smoothBass += ((activePlay ? bass : 0) - smoothBass) * atk;
      smoothMid += ((activePlay ? mid : 0) - smoothMid) * atk;
      smoothHigh += ((activePlay ? high : 0) - smoothHigh) * atk;
      smoothBeat += ((activePlay ? beat : 0) - smoothBeat) * (activePlay ? 0.34 : 0.1);
      phase += activePlay ? 0.02 + smoothBass * 0.026 : 0.004;

      const specLen = spectrum.length;

      // Duotone Horizon (Material 3): drive 18 chunky GPU scaleY capsules directly — zero canvas work!
      if (isDuotone) {
        for (let i = 0; i < DUOTONE_BAR_COUNT; i++) {
          const el = duotoneBarEls[i];
          if (!el) continue;
          const dist = Math.abs((i + 0.5) / DUOTONE_BAR_COUNT - 0.5) * 2;
          const bin = specLen > 0 ? Math.min(specLen - 1, Math.floor(dist * (specLen - 1))) : 0;
          const raw = activePlay && specLen > 0 ? (spectrum[bin] ?? 0) : 0;
          const wave = 0.22 + 0.14 * Math.sin(i * 0.72 + phase * 1.1);
          const target = activePlay
            ? Math.min(1, Math.max(0.18, wave * 0.45 + raw * 0.85 + smoothBass * DUO_CURVE[i] * 0.35 + smoothBeat * 0.12))
            : Math.max(0.18, 0.26 + 0.18 * Math.abs(Math.sin(i * 0.6 + 0.4)));
          DUO_SMOOTH[i] += (target - DUO_SMOOTH[i]) * (target > DUO_SMOOTH[i] ? 0.36 : 0.16);
          el.style.transform = `scaleY(${DUO_SMOOTH[i].toFixed(3)})`;
        }
        return;
      }

      const canvas = canvasEl;
      if (!canvas) return;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;

      const dpr = Math.min(2, window.devicePixelRatio || 1);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, stageW, stageH);

      if (!cachedGrad || cachedGradKey !== gradKey || cachedGradW !== stageW) {
        const g = ctx.createLinearGradient(0, 0, stageW, 0);
        g.addColorStop(0.0, palette.hexes[0] ?? "#f5f5f7");
        g.addColorStop(0.5, palette.hexes[1] ?? "#c8d0dc");
        g.addColorStop(1.0, palette.hexes[2] ?? palette.hexes[0] ?? "#f5f5f7");
        cachedGrad = g;
        cachedGradKey = gradKey;
        cachedGradW = stageW;
      }

      // 1. Concentric audio-reactive organic halo rings centered on cached album center
      if (artBaseR > 0) {
        const ringConfigs = [
          { rMul: 1.01, amp: 20 * (0.35 + smoothBass * 1.1), freq: 6, speed: 1.0, alpha: 0.60, width: 1.9 },
          { rMul: 1.12, amp: 24 * (0.28 + smoothMid * 1.15), freq: 8, speed: -0.75, alpha: 0.36, width: 1.45 },
          { rMul: 1.24, amp: 16 * (0.22 + smoothHigh * 1.05 + smoothBeat * 0.38), freq: 10, speed: 0.55, alpha: 0.22, width: 1.1 },
        ];
        const stepInc = lowEndMode ? 2 : 1;
        ctx.strokeStyle = cachedGrad;
        for (let rc = 0; rc < ringConfigs.length; rc++) {
          const ring = ringConfigs[rc];
          ctx.globalAlpha = ring.alpha;
          ctx.lineWidth = ring.width;
          ctx.beginPath();
          for (let i = 0; i <= RING_STEPS; i += stepInc) {
            const ang = ringAngles[i];
            const binIdx = specLen > 0 ? Math.min(specLen - 1, Math.round(ringSin2[i] * (specLen - 1))) : 0;
            const specBoost = activePlay && specLen > 0 ? (spectrum[binIdx] ?? 0) * 12 : 0;
            const wobble =
              Math.sin(ang * ring.freq + phase * ring.speed) * ring.amp * 0.65 +
              Math.cos(ang * (ring.freq - 2) - phase * ring.speed * 1.25) * ring.amp * 0.35 +
              specBoost;
            const r = artBaseR * ring.rMul + wobble;
            const x = artCx + ringCos[i] * r;
            const y = artCy + ringSin[i] * r;
            if (i === 0) ctx.moveTo(x, y);
            else ctx.lineTo(x, y);
          }
          ctx.closePath();
          ctx.stroke();
        }
      }

      // 2. Top & bottom mirrored gradient spectrum bars — SINGLE batched path fill!
      const barSpan = stageW / BAR_COUNT;
      const barW = Math.max(2, barSpan * 0.54);
      const halfPad = (barSpan - barW) * 0.5;
      const maxBarH = Math.min(90, stageH * 0.13);
      const minBarH = 6;
      const rad = Math.min(barW * 0.5, 4);

      ctx.fillStyle = cachedGrad;
      ctx.globalAlpha = 0.88;
      ctx.beginPath();

      for (let i = 0; i < BAR_COUNT; i++) {
        const norm = barNorms[i];
        const mapped = specLen > 0 ? Math.min(specLen - 1, Math.floor(norm * (specLen - 1))) : 0;
        const rawSpec = activePlay && specLen > 0 ? spectrum[mapped] ?? 0 : 0;
        const idleWave =
          0.16 +
          0.13 * Math.sin(norm * Math.PI * 3 + phase * 0.55) +
          0.07 * Math.cos(i * 0.4 - phase * 0.35);
        const target = activePlay
          ? Math.min(1, idleWave * 0.48 + rawSpec * 0.90 + smoothBass * barBassCurves[i] * 0.32)
          : Math.max(0.06, 0.12 + 0.08 * Math.abs(Math.sin(i * 0.32)));

        smoothBars[i] += (target - smoothBars[i]) * (target > smoothBars[i] ? 0.38 : 0.14);
        const barH = Math.max(minBarH, smoothBars[i] * maxBarH);
        const x = i * barSpan + halfPad;

        ctx.roundRect(x, 0, barW, barH, [0, 0, rad, rad]);
        ctx.roundRect(x, stageH - barH, barW, barH, [rad, rad, 0, 0]);
      }
      ctx.fill();
    };

    rafId = requestAnimationFrame(draw);

    return () => {
      disposed = true;
      ro?.disconnect();
      window.removeEventListener("resize", measure);
      if (rafId) cancelAnimationFrame(rafId);
      if (snapRaf1) cancelAnimationFrame(snapRaf1);
      if (snapRaf2) cancelAnimationFrame(snapRaf2);
      if (hideTimer) window.clearTimeout(hideTimer);
    };
  });
</script>

<svelte:window
  onmousemove={revealControls}
  onmousedown={revealControls}
  onkeydown={(e) => {
    if (e.code === "Escape" && settingsOpen) {
      e.preventDefault();
      e.stopPropagation();
      settingsOpen = false;
      revealControls();
      return;
    }
    revealControls();
  }}
/>

<section
  class="stage-root"
  class:duotone={isDuotone}
  class:controls-hidden={!controlsVisible}
  class:low-end={lowEndMode}
  bind:this={stageEl}
  style={stageVars}
  aria-label="Now Playing Stage"
>
  {#if isDuotone}
    <!-- Material 3 Expressive: Duotone Horizon Stage -->
    <div class="dh-bg" aria-hidden="true">
      <img
        src={backdropSrc}
        alt=""
        class:portrait={usingArtistPortrait}
        class:album-fallback={!usingArtistPortrait}
        decoding="async"
        referrerpolicy="no-referrer"
        onerror={(e) => {
          const img = e.currentTarget as HTMLImageElement;
          if (img.src !== (coverUrl || sonidoLogo)) img.src = coverUrl || sonidoLogo;
        }}
      />
      <div class="dh-tint"></div>
      <div class="dh-fade"></div>
    </div>

    <!-- 18 Chunky Rounded Capsule Audio Bars (GPU scaleY, zero canvas) -->
    <div class="dh-eq" aria-hidden="true">
      {#each DUOTONE_BAR_INDICES as idx (idx)}
        <span
          class="dh-eq-bar"
          bind:this={duotoneBarEls[idx]}
          style="transform: scaleY(0.28);"
        ></span>
      {/each}
    </div>

    <!-- Top Chrome (auto-hides on idle) -->
    <header class="stage-topbar stage-chrome">
      <div class="dh-top-pill">
        <span class="dh-brand-dot" aria-hidden="true"></span>
        <div class="pf-copy">
          <span class="pf-kicker">
            {isBuffering ? "BUFFERING" : currentTrack?.album ? "PLAYING FROM ALBUM" : "NOW PLAYING"}
          </span>
          <strong>
            {currentTrack?.album || (audioQuality ? audioQuality : `Output · ${(sampleRate / 1000).toFixed(1)} kHz`)}
          </strong>
        </div>
        {#if audioQuality && !isBuffering}
          <span class="dh-badge">{audioQuality}</span>
        {/if}
        {#if currentTrack?.cached}
          <span class="dh-badge">Offline</span>
        {/if}
      </div>

      <div class="stage-top-actions">
        <button
          type="button"
          class="dh-icon-btn"
          class:drawer-active={settingsOpen}
          onclick={toggleSettingsDrawer}
          title="Lyrics & Stage Settings"
          aria-label="Lyrics & Stage Settings"
          aria-expanded={settingsOpen}
        >
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.9">
            <circle cx="12" cy="12" r="3" />
            <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51h.01a1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
        {#if onToggleFullscreen}
          <button
            type="button"
            class="dh-icon-btn"
            onclick={onToggleFullscreen}
            title={isFullscreen ? "Exit Fullscreen (F)" : "Enter Fullscreen (F)"}
            aria-label={isFullscreen ? "Exit Fullscreen" : "Enter Fullscreen"}
          >
            {#if isFullscreen}
              <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M9 3v6H3M15 3v6h6M9 21v-6H3M15 21v-6h6" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
            {:else}
              <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
            {/if}
          </button>
        {/if}
        {#if onExit}
          <button
            type="button"
            class="dh-icon-btn"
            onclick={onExit}
            title="Back to Home"
            aria-label="Back to Home"
          >
            <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.2">
              <path d="M18 6 6 18M6 6l12 12" stroke-linecap="round" />
            </svg>
          </button>
        {/if}
      </div>
    </header>

    <!-- Left Vertical Volume Slider (auto-hides on idle; no AutoEQ slider) -->
    <div class="dh-vol stage-chrome">
      <span class="dh-vol-pct">{Math.round(volume * 100)}%</span>
      <input
        class="dh-vert-slider"
        type="range"
        min="0"
        max="1"
        step="0.01"
        value={volume}
        aria-label="Volume"
        oninput={(e) => {
          revealControls();
          onVolumeChange(Number((e.currentTarget as HTMLInputElement).value));
        }}
      />
      <button
        type="button"
        class="vol-mute-btn"
        onclick={toggleMute}
        title={volume <= 0.01 ? "Unmute" : "Mute"}
        aria-label={volume <= 0.01 ? "Unmute" : "Mute"}
      >
        <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2">
          <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" stroke-linejoin="round" />
          {#if volume <= 0.01}
            <path d="m22 9-6 6M16 9l6 6" stroke-linecap="round" />
          {:else if volume < 0.5}
            <path d="M15.54 8.46a5 5 0 0 1 0 7.07" stroke-linecap="round" />
          {:else}
            <path d="M15.54 8.46a5 5 0 0 1 0 7.07" stroke-linecap="round" />
            <path d="M19.07 4.93a10 10 0 0 1 0 14.14" stroke-linecap="round" />
          {/if}
        </svg>
      </button>
    </div>

    <!-- Right-side Floating Synced Lyrics in Duotone Negative Space -->
    <div class="dh-lyrics-zone">
      {#if isInterlude}
        <div class="interlude-dots dh-dots" aria-hidden="true">
          <span></span><span></span><span></span>
        </div>
      {/if}

      {#if lyricLines.length === 0}
        <p class="dh-lyrics-placeholder">
          {#if lyrics?.source === "Loading"}
            Loading lyrics...
          {:else}
            {currentTrack ? "♪ Instrumental / No synced lyrics" : "Pick a track to start playing"}
          {/if}
        </p>
      {:else}
        <div class="lyrics-viewport dh-lyrics-vp" bind:this={lyricsViewportEl}>
          <div
            class="lyrics-stack dh-lyrics-stack"
            class:snap={lyricsSnap}
            bind:this={lyricsTrackEl}
            style={`transform: translate3d(0, ${lyricsOffsetY.toFixed(1)}px, 0);`}
          >
            {#each lyricLines as line, idx (idx)}
              {@const isPlain = lyrics?.syncMode === "plain"}
              {@const isActive = isPlain ? idx === 0 : idx === activeIdx}
              {@const isPast = !isPlain && activeIdx >= 0 && idx < activeIdx}
              {@const dist = isPlain ? 0 : Math.abs(idx - (activeIdx >= 0 ? activeIdx : 0))}
              <button
                type="button"
                data-np-line={idx}
                class="st-lyric dh-lyric"
                class:active={isActive}
                class:prev={isPast}
                class:far={dist >= 3}
                onclick={() => {
                  if (!isPlain) {
                    onSeekCommitMs(Math.max(0, line.startMs + offsetMs));
                  }
                }}
              >
                {#if isActive && !isPlain}
                  {#each effectiveWordsForLine(line) as word, wi (wi)}
                    {@const wp = wordSweepProgress(word, effPosMs)}
                    <span
                      class="dh-sw-word"
                      class:singing={wp > 0.001 && wp < 0.999}
                      class:sung={wp >= 0.999}
                      data-word={word.text}
                      style={sweepStyle(wp, effPosMs, wi)}
                    >{word.text}</span>
                  {/each}
                {:else}
                  {line.text}
                {/if}
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>

    <!-- Bottom-Left Monumental Album Cover + Title & Artist -->
    <div class="dh-meta">
      <div
        class="dh-art"
        bind:this={artBoxEl}
        style={!lowEndMode && isPlaying ? `transform: scale(${1 + beat * 0.018});` : ""}
      >
        <img
          src={coverUrl || sonidoLogo}
          alt={currentTrack?.title || "Sonido"}
          decoding="async"
          referrerpolicy="no-referrer"
        />
      </div>
      <div class="dh-meta-copy">
        <h1>{currentTrack ? currentTrack.title : "Nothing playing"}</h1>
        <p class="dh-meta-artist">{currentTrack ? currentTrack.artist : "Search or pick any song to play"}</p>
        {#if currentTrack?.album}
          <p class="dh-meta-album">{currentTrack.album}</p>
        {/if}
      </div>
    </div>

    <!-- Bottom-Center Minimal Control Row (Wavy Seekbar + Squircle Play/Pause, auto-hides on idle) -->
    <div class="dh-controls stage-chrome">
      <div class="dh-seek-row">
        <span>{formatMs(displayPosMs)}</span>
        <button
          type="button"
          class="dh-wave-seek"
          class:playing={isPlaying && !lowEndMode}
          aria-label="Seek position"
          onclick={handleSeekClick}
        >
          <span class="dh-wave-track"></span>
          <span
            class="dh-wave-fill"
            style={`clip-path: inset(0 ${(100 - progressRatio * 100).toFixed(2)}% 0 0);`}
          ></span>
          <span
            class="hairline-dot-track"
            style={`transform: translate3d(${(progressRatio * 100).toFixed(3)}%, 0, 0);`}
          >
            <span class="dh-thumb"></span>
          </span>
        </button>
        <span>{durationMs > 0 ? `-${formatMs(Math.max(0, durationMs - displayPosMs))}` : "0:00"}</span>
      </div>

      <div class="dh-transport">
        <button
          type="button"
          class="dh-t-btn"
          class:active={shuffleEnabled}
          onclick={onToggleShuffle}
          title={shuffleEnabled ? "Shuffle: On" : "Shuffle: Off"}
          aria-label="Shuffle"
        >
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
        <button type="button" class="dh-t-btn" onclick={onPrev} title="Previous" aria-label="Previous">
          <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor">
            <path d="M6 6h2v12H6zm3.5 6 9-6v12z" />
          </svg>
        </button>
        <button
          type="button"
          class="dh-play-btn"
          class:is-playing={isPlaying}
          onclick={onTogglePlay}
          title="Play / Pause"
          aria-label="Play or Pause"
        >
          {#if isPlaying}
            <svg viewBox="0 0 24 24" width="24" height="24" fill="currentColor">
              <path d="M7 5h3.5v14H7zm6.5 0H17v14h-3.5z" />
            </svg>
          {:else}
            <svg viewBox="0 0 24 24" width="24" height="24" fill="currentColor">
              <path d="M8 5v14l11-7z" />
            </svg>
          {/if}
        </button>
        <button type="button" class="dh-t-btn" onclick={onNext} title="Next" aria-label="Next">
          <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor">
            <path d="M16 6h2v12h-2zM5.5 18l9-6-9-6z" />
          </svg>
        </button>
        <button
          type="button"
          class="dh-t-btn repeat-btn"
          class:active={repeatMode !== "off"}
          onclick={onCycleRepeat}
          title={repeatMode === "one" ? "Repeat: One" : repeatMode === "all" ? "Repeat: All" : "Repeat: Off"}
          aria-label={`Repeat: ${repeatMode}`}
        >
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2">
            <path d="m17 2 4 4-4 4" stroke-linecap="round" stroke-linejoin="round" />
            <path d="M3 11v-1a4 4 0 0 1 4-4h14" stroke-linecap="round" stroke-linejoin="round" />
            <path d="m7 22-4-4 4-4" stroke-linecap="round" stroke-linejoin="round" />
            <path d="M21 13v1a4 4 0 0 1-4 4H3" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
          {#if repeatMode === "one"}
            <span class="rep-1">1</span>
          {/if}
        </button>
        <button
          type="button"
          class="dh-t-btn"
          class:active={autoQueueEnabled}
          onclick={onToggleAutoQueue}
          title={autoQueueEnabled ? "Auto-Queue: On" : "Auto-Queue: Off"}
          aria-label="Auto-Queue"
        >
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M18.178 8c5.096 0 5.096 8 0 8-5.095 0-7.133-8-12.739-8-4.585 0-4.585 8 0 8 5.606 0 7.644-8 12.74-8z" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
        <button type="button" class="dh-t-btn" onclick={onStop} title="Stop" aria-label="Stop">
          <svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor">
            <rect x="6" y="6" width="12" height="12" rx="2" />
          </svg>
        </button>
        <button type="button" class="dh-pill-btn" onclick={onOpenCinemaStage}>Cinema</button>
      </div>
    </div>

    <!-- Bottom-Right Lyrics Offset & Full Lyrics Shortcut (auto-hides on idle) -->
    <div class="stage-bottom-right stage-chrome">
      {#if onOffsetDelta}
        <div class="dh-offset-pill">
          <button type="button" onclick={() => onOffsetDelta(-250)}>-0.25s</button>
          <span>lyrics {offsetMs >= 0 ? `+${(offsetMs / 1000).toFixed(2)}s` : `${(offsetMs / 1000).toFixed(2)}s`}</span>
          <button type="button" onclick={() => onOffsetDelta(250)}>+0.25s</button>
        </div>
      {/if}
      <button type="button" class="dh-pill-btn" onclick={onOpenLyrics}>Full Lyrics</button>
    </div>
  {:else}
  <!-- Liquid Glass: Artist Backdrop Stage -->
  <!-- Full-bleed Artist Portrait (or crisp Album Cover fallback) -->
  <div class="stage-bg" aria-hidden="true">
    <img
      src={backdropSrc}
      alt=""
      class:portrait={usingArtistPortrait}
      class:album-fallback={!usingArtistPortrait}
      decoding="async"
      referrerpolicy="no-referrer"
      onerror={(e) => {
        const img = e.currentTarget as HTMLImageElement;
        if (img.src !== (coverUrl || sonidoLogo)) img.src = coverUrl || sonidoLogo;
      }}
    />
    <div class="stage-scrim"></div>
  </div>

  <!-- Single 60 Hz Canvas: Mirrored Gradient Spectrum Bars + 3 Radial Halo Rings -->
  <canvas class="stage-canvas" bind:this={canvasEl} aria-hidden="true"></canvas>

  <!-- Top Bar (auto-hides on idle) -->
  <header class="stage-topbar stage-chrome">
    <div class="playing-from-pill">
      <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
        <path d="M4 6h16M4 12h12M4 18h8" stroke-linecap="round" />
      </svg>
      <div class="pf-copy">
        <span class="pf-kicker">
          {isBuffering ? "BUFFERING" : currentTrack?.album ? "PLAYING FROM ALBUM" : "NOW PLAYING"}
        </span>
        <strong>
          {currentTrack?.album || (audioQuality ? audioQuality : `Output · ${(sampleRate / 1000).toFixed(1)} kHz`)}
        </strong>
      </div>
      {#if audioQuality && !isBuffering}
        <span class="quality-badge">{audioQuality}</span>
      {/if}
      {#if currentTrack?.cached}
        <span class="quality-badge">Offline</span>
      {/if}
    </div>

    <div class="stage-top-actions">
      <button
        type="button"
        class="chrome-icon-btn"
        class:drawer-active={settingsOpen}
        onclick={toggleSettingsDrawer}
        title="Lyrics & Stage Settings"
        aria-label="Lyrics & Stage Settings"
        aria-expanded={settingsOpen}
      >
        <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.9">
          <circle cx="12" cy="12" r="3" />
          <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51h.01a1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>
      {#if onToggleFullscreen}
        <button
          type="button"
          class="chrome-icon-btn"
          onclick={onToggleFullscreen}
          title={isFullscreen ? "Exit Fullscreen (F)" : "Enter Fullscreen (F)"}
          aria-label={isFullscreen ? "Exit Fullscreen" : "Enter Fullscreen"}
        >
          {#if isFullscreen}
            <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M9 3v6H3M15 3v6h6M9 21v-6H3M15 21v-6h6" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          {:else}
            <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          {/if}
        </button>
      {/if}

      {#if onExit}
        <button
          type="button"
          class="chrome-icon-btn"
          onclick={onExit}
          title="Back to Home"
          aria-label="Back to Home"
        >
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.2">
            <path d="M18 6 6 18M6 6l12 12" stroke-linecap="round" />
          </svg>
        </button>
      {/if}
    </div>
  </header>

  <!-- Main Stage Grid: Left Album Cover + Volume + Transport | Right Synced Lyrics -->
  <div class="stage-grid">
    <div class="art-zone">
      <div class="art-with-volume">
        <!-- Left vertical Volume Slider (auto-hides on idle; no AutoEQ slider on right!) -->
        <div class="vert-vol stage-chrome">
          <span class="vert-vol-pct">{Math.round(volume * 100)}%</span>
          <input
            class="vert-slider"
            type="range"
            min="0"
            max="1"
            step="0.01"
            value={volume}
            aria-label="Volume"
            oninput={(e) => {
              revealControls();
              onVolumeChange(Number((e.currentTarget as HTMLInputElement).value));
            }}
          />
          <button
            type="button"
            class="vol-mute-btn"
            onclick={toggleMute}
            title={volume <= 0.01 ? "Unmute" : "Mute"}
            aria-label={volume <= 0.01 ? "Unmute" : "Mute"}
          >
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2">
              <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" stroke-linejoin="round" />
              {#if volume <= 0.01}
                <path d="m22 9-6 6M16 9l6 6" stroke-linecap="round" />
              {:else if volume < 0.5}
                <path d="M15.54 8.46a5 5 0 0 1 0 7.07" stroke-linecap="round" />
              {:else}
                <path d="M15.54 8.46a5 5 0 0 1 0 7.07" stroke-linecap="round" />
                <path d="M19.07 4.93a10 10 0 0 1 0 14.14" stroke-linecap="round" />
              {/if}
            </svg>
          </button>
        </div>

        <div
          class="art-frame"
          bind:this={artBoxEl}
          style={!lowEndMode && isPlaying ? `transform: scale(${1 + beat * 0.02});` : ""}
        >
          <img
            src={coverUrl || sonidoLogo}
            alt={currentTrack?.title || "Sonido"}
            decoding="async"
            referrerpolicy="no-referrer"
          />
        </div>
      </div>

      <!-- Compact Transport & Hairline Seekbar (auto-hides on idle) -->
      <div class="stage-controls stage-chrome">
        <div class="transport-row">
          <button
            type="button"
            class="t-btn"
            class:active={shuffleEnabled}
            onclick={onToggleShuffle}
            title={shuffleEnabled ? "Shuffle: On" : "Shuffle: Off"}
            aria-label="Shuffle"
          >
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
          <button type="button" class="t-btn" onclick={onPrev} title="Previous" aria-label="Previous">
            <svg viewBox="0 0 24 24" width="18" height="18" fill="currentColor">
              <path d="M6 6h2v12H6zm3.5 6 9-6v12z" />
            </svg>
          </button>
          <button type="button" class="t-btn play" onclick={onTogglePlay} title="Play / Pause" aria-label="Play or Pause">
            {#if isPlaying}
              <svg viewBox="0 0 24 24" width="22" height="22" fill="currentColor">
                <path d="M7 5h3.5v14H7zm6.5 0H17v14h-3.5z" />
              </svg>
            {:else}
              <svg viewBox="0 0 24 24" width="22" height="22" fill="currentColor">
                <path d="M8 5v14l11-7z" />
              </svg>
            {/if}
          </button>
          <button type="button" class="t-btn" onclick={onNext} title="Next" aria-label="Next">
            <svg viewBox="0 0 24 24" width="18" height="18" fill="currentColor">
              <path d="M16 6h2v12h-2zM5.5 18l9-6-9-6z" />
            </svg>
          </button>
          <button
            type="button"
            class="t-btn repeat-btn"
            class:active={repeatMode !== "off"}
            onclick={onCycleRepeat}
            title={repeatMode === "one" ? "Repeat: One" : repeatMode === "all" ? "Repeat: All" : "Repeat: Off"}
            aria-label={`Repeat: ${repeatMode}`}
          >
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2">
              <path d="m17 2 4 4-4 4" stroke-linecap="round" stroke-linejoin="round" />
              <path d="M3 11v-1a4 4 0 0 1 4-4h14" stroke-linecap="round" stroke-linejoin="round" />
              <path d="m7 22-4-4 4-4" stroke-linecap="round" stroke-linejoin="round" />
              <path d="M21 13v1a4 4 0 0 1-4 4H3" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
            {#if repeatMode === "one"}
              <span class="rep-1">1</span>
            {/if}
          </button>
          <button
            type="button"
            class="t-btn"
            class:active={autoQueueEnabled}
            onclick={onToggleAutoQueue}
            title={autoQueueEnabled ? "Auto-Queue: On" : "Auto-Queue: Off"}
            aria-label="Auto-Queue"
          >
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M18.178 8c5.096 0 5.096 8 0 8-5.095 0-7.133-8-12.739-8-4.585 0-4.585 8 0 8 5.606 0 7.644-8 12.74-8z" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
          <button type="button" class="t-btn" onclick={onStop} title="Stop" aria-label="Stop">
            <svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor">
              <rect x="6" y="6" width="12" height="12" rx="2" />
            </svg>
          </button>
          <button type="button" class="t-pill" onclick={onOpenCinemaStage}>Cinema</button>
        </div>

        <div class="seek-row">
          <span>{formatMs(displayPosMs)}</span>
          <button
            type="button"
            class="hairline-seek"
            aria-label="Seek position"
            onclick={handleSeekClick}
          >
            <span class="hairline-fill" style={`transform: scaleX(${progressRatio.toFixed(4)});`}></span>
            <span class="hairline-dot-track" style={`transform: translate3d(${(progressRatio * 100).toFixed(3)}%, 0, 0);`}>
              <span class="hairline-dot"></span>
            </span>
          </button>
          <span>{durationMs > 0 ? `-${formatMs(Math.max(0, durationMs - displayPosMs))}` : "0:00"}</span>
        </div>
      </div>
    </div>

    <!-- Right-aligned Oversized Synced Lyrics with Smooth GPU Glide Viewport -->
    <div class="lyrics-zone">
      {#if isInterlude}
        <div class="interlude-dots" aria-hidden="true">
          <span></span><span></span><span></span>
        </div>
      {/if}

      {#if lyricLines.length === 0}
        <p class="lyrics-placeholder">
          {#if lyrics?.source === "Loading"}
            Loading lyrics...
          {:else}
            {currentTrack ? "♪ Instrumental / No synced lyrics" : "Pick a track to start playing"}
          {/if}
        </p>
      {:else}
        <div class="lyrics-viewport" bind:this={lyricsViewportEl}>
          <div
            class="lyrics-stack"
            class:snap={lyricsSnap}
            bind:this={lyricsTrackEl}
            style={`transform: translate3d(0, ${lyricsOffsetY.toFixed(1)}px, 0);`}
          >
            {#each lyricLines as line, idx (idx)}
              {@const isPlain = lyrics?.syncMode === "plain"}
              {@const isActive = isPlain ? idx === 0 : idx === activeIdx}
              {@const isPast = !isPlain && activeIdx >= 0 && idx < activeIdx}
              {@const dist = isPlain ? 0 : Math.abs(idx - (activeIdx >= 0 ? activeIdx : 0))}
              <button
                type="button"
                data-np-line={idx}
                class="st-lyric"
                class:active={isActive}
                class:prev={isPast}
                class:far={dist >= 3}
                onclick={() => {
                  if (!isPlain) {
                    onSeekCommitMs(Math.max(0, line.startMs + offsetMs));
                  }
                }}
              >
                {#if isActive && !isPlain}
                  {#each effectiveWordsForLine(line) as word, wi (wi)}
                    {@const wp = wordSweepProgress(word, effPosMs)}
                    <span
                      class="sw-word"
                      class:singing={wp > 0.001 && wp < 0.999}
                      class:sung={wp >= 0.999}
                      data-word={word.text}
                      style={sweepStyle(wp, effPosMs, wi)}
                    >{word.text}</span>
                  {/each}
                {:else}
                  {line.text}
                {/if}
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  </div>

  <!-- Bottom-Left Track Metadata (with soft readability scrim over bottom spectrum) -->
  <div class="stage-track-meta">
    <div class="meta-scrim" aria-hidden="true"></div>
    <div class="meta-inner">
      <h1>♪ {currentTrack ? currentTrack.title : "Nothing playing"}</h1>
      <p class="meta-artist">
        {#if currentTrack}
          <span class="meta-sub-row">👤 {currentTrack.artist}</span>
          {#if currentTrack.album}
            <span class="meta-sub-row">◉ {currentTrack.album}</span>
          {/if}
        {:else}
          Search or pick any song to play
        {/if}
      </p>
    </div>
  </div>

  <!-- Bottom-Right Lyrics Offset & Full Lyrics Shortcut (auto-hides on idle) -->
  <div class="stage-bottom-right stage-chrome">
    {#if onOffsetDelta}
      <div class="offset-pill">
        <button type="button" onclick={() => onOffsetDelta(-250)}>-0.25s</button>
        <span>lyrics {offsetMs >= 0 ? `+${(offsetMs / 1000).toFixed(2)}s` : `${(offsetMs / 1000).toFixed(2)}s`}</span>
        <button type="button" onclick={() => onOffsetDelta(250)}>+0.25s</button>
      </div>
    {/if}
    <button type="button" class="chrome-text-btn" onclick={onOpenLyrics}>Full Lyrics</button>
  </div>
  {/if}

  {#if settingsOpen}
    <div
      class="np-pop-scrim"
      role="presentation"
      onclick={(e) => {
        if (e.target === e.currentTarget) toggleSettingsDrawer();
      }}
    >
      <div class="np-popover" role="dialog" aria-modal="true" aria-label="Now Playing Settings">
        <div class="np-drawer-head">
          <div>
            <h3>Lyrics &amp; Stage</h3>
            <p>Live lyrics and stage options</p>
          </div>
          <button
            type="button"
            class="np-drawer-close"
            aria-label="Close settings"
            onclick={toggleSettingsDrawer}
          >
            ✕
          </button>
        </div>

        <div class="np-drawer-section">
          <span class="np-sec-title">Lyrics</span>

          {#if lyricsProviders.length > 0 && onSelectLyricsProvider}
            {@const currentProviderId = lyricsConfig?.provider || "auto"}
            {@const currentProviderLabel =
              lyricsProviders.find((p) => p.id === currentProviderId)?.label ?? "Auto (Best Sync)"}
            <div class="np-field">
              <div class="np-select-row">
                <button
                  type="button"
                  class="np-provider-trigger"
                  class:open={providerMenuOpen}
                  aria-expanded={providerMenuOpen}
                  onclick={() => (providerMenuOpen = !providerMenuOpen)}
                >
                  <div class="np-provider-trigger-text">
                    <span class="np-trigger-label">Provider</span>
                    <strong>{currentProviderLabel}</strong>
                  </div>
                  <svg
                    class="np-chevron"
                    class:rotated={providerMenuOpen}
                    viewBox="0 0 24 24"
                    width="15"
                    height="15"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2.2"
                  >
                    <path d="m6 9 6 6 6-6" stroke-linecap="round" stroke-linejoin="round" />
                  </svg>
                </button>
                {#if onRefreshLyrics}
                  <button
                    type="button"
                    class="np-mini-btn np-refresh-btn"
                    disabled={isRefreshingLyrics}
                    title="Refetch lyrics"
                    onclick={onRefreshLyrics}
                  >
                    {isRefreshingLyrics ? "…" : "↻"}
                  </button>
                {/if}
              </div>

              {#if lyrics?.source}
                <span class="np-source-badge">{lyrics.source}</span>
              {/if}

              {#if providerMenuOpen}
                <div class="np-provider-drawer" role="listbox" aria-label="Lyrics providers">
                  {#each lyricsProviders as p (p.id)}
                    {@const active = p.id === currentProviderId}
                    <button
                      type="button"
                      role="option"
                      aria-selected={active}
                      class="np-provider-opt"
                      class:active
                      onclick={() => {
                        onSelectLyricsProvider(p.id);
                        providerMenuOpen = false;
                      }}
                    >
                      <span>{p.label}</span>
                      {#if active}
                        <span class="np-check">✓</span>
                      {/if}
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}

          {#if onToggleRomanize}
            <div class="np-row">
              <div>
                <span>Romanize Lyrics</span>
                <small>{hasRomanized ? "Show Latin transliteration" : "Active for non-Latin scripts"}</small>
              </div>
              <button
                type="button"
                class="np-switch"
                class:on={romanizeEnabled}
                aria-label="Toggle romanized lyrics"
                aria-pressed={romanizeEnabled}
                onclick={onToggleRomanize}
              ></button>
            </div>
          {/if}

          {#if onOffsetDelta}
            <div class="np-field">
              <div class="np-row">
                <div>
                  <span>Timing Offset</span>
                  <small>Resets automatically on next song</small>
                </div>
                <strong>{offsetMs >= 0 ? `+${(offsetMs / 1000).toFixed(2)}s` : `${(offsetMs / 1000).toFixed(2)}s`}</strong>
              </div>
              <div class="np-offset-row">
                <button type="button" class="np-mini-btn" onclick={() => onOffsetDelta(-250)}>-0.25s</button>
                {#if onResetOffset}
                  <button type="button" class="np-mini-btn" onclick={onResetOffset}>Reset</button>
                {/if}
                <button type="button" class="np-mini-btn" onclick={() => onOffsetDelta(250)}>+0.25s</button>
              </div>
            </div>
          {/if}
        </div>

        <div class="np-drawer-section">
          <span class="np-sec-title">Stage Views</span>
          <div class="np-quick-grid">
            <button
              type="button"
              class="np-mini-btn"
              onclick={() => {
                settingsOpen = false;
                providerMenuOpen = false;
                onOpenLyrics();
              }}
            >
              Full Lyrics
            </button>
            <button
              type="button"
              class="np-mini-btn"
              onclick={() => {
                settingsOpen = false;
                providerMenuOpen = false;
                onOpenCinemaStage();
              }}
            >
              Cinema Stage
            </button>
          </div>
        </div>
      </div>
    </div>
  {/if}
</section>

<style>
  .stage-root {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #07080c;
    color: #ffffff;
    font-family: var(--font-sans);
    user-select: none;
  }

  .stage-root.controls-hidden {
    cursor: none;
  }

  .stage-bg {
    position: absolute;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    pointer-events: none;
  }

  .stage-bg img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    transition: opacity 0.45s ease;
  }

  .stage-bg img.portrait {
    object-position: center 18%;
    opacity: 0.42;
    filter: saturate(112%) contrast(1.04);
  }

  .stage-bg img.album-fallback {
    object-position: center;
    opacity: 0.34;
    filter: blur(28px) saturate(130%);
    transform: scale(1.12);
  }

  .stage-scrim {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(90deg, rgba(6, 7, 11, 0.72) 0%, rgba(6, 7, 11, 0.40) 48%, rgba(6, 7, 11, 0.74) 100%),
      linear-gradient(180deg, rgba(6, 7, 11, 0.56) 0%, rgba(6, 7, 11, 0.10) 45%, rgba(6, 7, 11, 0.76) 100%);
  }

  .stage-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: 1;
    pointer-events: none;
  }

  .stage-chrome {
    transform: translate3d(0, 0, 0);
    transition: opacity 0.35s ease, transform 0.35s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .controls-hidden .stage-chrome {
    opacity: 0;
    pointer-events: none;
  }

  .stage-topbar {
    position: absolute;
    top: 22px;
    left: 24px;
    right: 24px;
    z-index: 6;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .playing-from-pill {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    padding: 8px 14px;
    border-radius: 14px;
    background: rgba(14, 16, 22, 0.62);
    border: 1px solid rgba(255, 255, 255, 0.16);
    backdrop-filter: blur(10px);
    -webkit-backdrop-filter: blur(10px);
    max-width: min(560px, 72vw);
  }

  .pf-copy {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .pf-kicker {
    font-size: 0.62rem;
    font-weight: 700;
    letter-spacing: 0.1em;
    color: rgba(255, 255, 255, 0.62);
  }

  .pf-copy strong {
    font-size: 0.82rem;
    font-weight: 600;
    color: #fff;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .quality-badge {
    font-size: 0.68rem;
    font-weight: 600;
    padding: 3px 9px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.12);
    color: rgba(255, 255, 255, 0.9);
    white-space: nowrap;
  }

  .stage-top-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .chrome-icon-btn {
    width: 38px;
    height: 38px;
    border-radius: 999px;
    display: grid;
    place-items: center;
    background: rgba(14, 16, 22, 0.62);
    border: 1px solid rgba(255, 255, 255, 0.18);
    color: #ffffff;
    backdrop-filter: blur(10px);
    -webkit-backdrop-filter: blur(10px);
    transition: background 0.16s ease, transform 0.16s ease;
  }

  .chrome-icon-btn:hover {
    background: rgba(255, 255, 255, 0.2);
    transform: scale(1.04);
  }

  .stage-grid {
    position: relative;
    z-index: 3;
    width: 100%;
    height: 100%;
    display: grid;
    grid-template-columns: minmax(340px, 46%) 1fr;
    align-items: center;
    gap: 44px;
    padding: 88px 56px 124px 44px;
  }

  .art-zone {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 18px;
  }

  .art-with-volume {
    display: flex;
    align-items: center;
    gap: 18px;
  }

  .vert-vol {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 10px 6px;
    border-radius: 999px;
    background: rgba(10, 12, 18, 0.42);
    border: 1px solid rgba(255, 255, 255, 0.12);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
  }

  .vert-vol-pct {
    font-size: 0.68rem;
    font-weight: 700;
    color: rgba(255, 255, 255, 0.85);
    font-variant-numeric: tabular-nums;
  }

  .vert-slider {
    -webkit-appearance: slider-vertical;
    appearance: slider-vertical;
    writing-mode: vertical-lr;
    direction: rtl;
    width: 16px;
    height: 132px;
    accent-color: #ffffff;
    cursor: pointer;
  }

  .vol-mute-btn {
    width: 26px;
    height: 26px;
    display: grid;
    place-items: center;
    color: rgba(255, 255, 255, 0.8);
  }

  .vol-mute-btn:hover {
    color: #fff;
  }

  .art-frame {
    width: clamp(230px, 28vw, 370px);
    aspect-ratio: 1 / 1;
    border-radius: 6px;
    overflow: hidden;
    box-shadow: 0 28px 68px rgba(0, 0, 0, 0.64);
    transition: transform 0.12s ease-out;
  }

  .art-frame img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .stage-controls {
    width: min(370px, 100%);
    margin-left: 44px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .transport-row {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .t-btn {
    position: relative;
    width: 34px;
    height: 34px;
    border-radius: 999px;
    display: grid;
    place-items: center;
    color: rgba(255, 255, 255, 0.82);
    background: transparent;
    transition: color 0.14s ease, background 0.14s ease;
  }

  .t-btn:hover {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.14);
  }

  .t-btn.active {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.22);
  }

  .t-btn.play {
    width: 42px;
    height: 42px;
    color: #ffffff;
    background: rgba(255, 255, 255, 0.16);
    border: 1px solid rgba(255, 255, 255, 0.28);
  }

  .t-btn.play:hover {
    background: rgba(255, 255, 255, 0.26);
  }

  .rep-1 {
    position: absolute;
    font-size: 0.54rem;
    font-weight: 800;
    pointer-events: none;
  }

  .t-pill {
    padding: 5px 11px;
    border-radius: 999px;
    font-size: 0.72rem;
    font-weight: 600;
    color: #fff;
    background: rgba(255, 255, 255, 0.12);
    border: 1px solid rgba(255, 255, 255, 0.2);
  }

  .t-pill:hover {
    background: rgba(255, 255, 255, 0.24);
  }

  .seek-row {
    display: grid;
    grid-template-columns: 38px 1fr 42px;
    align-items: center;
    gap: 10px;
    font-size: 0.72rem;
    color: rgba(255, 255, 255, 0.78);
    font-variant-numeric: tabular-nums;
  }

  .hairline-seek {
    position: relative;
    height: 18px;
    display: flex;
    align-items: center;
    background: transparent;
    cursor: pointer;
  }

  .hairline-seek::before {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    height: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.24);
  }

  .hairline-fill {
    position: relative;
    width: 100%;
    height: 3px;
    border-radius: 999px;
    background: #ffffff;
    transform-origin: left center;
    will-change: transform;
    pointer-events: none;
  }

  .hairline-dot-track {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    will-change: transform;
    pointer-events: none;
  }

  .hairline-dot {
    width: 10px;
    height: 10px;
    border-radius: 999px;
    background: #ffffff;
    transform: translateX(-50%);
    pointer-events: none;
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.45);
  }

  .lyrics-zone {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    justify-content: center;
    text-align: right;
    min-width: 0;
    padding-left: 16px;
    overflow: visible;
  }

  .interlude-dots {
    display: flex;
    gap: 7px;
    margin-bottom: 14px;
  }

  .interlude-dots span {
    width: 8px;
    height: 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.85);
    animation: dotPulse 1.4s ease-in-out infinite;
  }

  .interlude-dots span:nth-child(2) { animation-delay: 0.2s; }
  .interlude-dots span:nth-child(3) { animation-delay: 0.4s; }

  @keyframes dotPulse {
    0%, 100% { opacity: 0.35; transform: scale(0.85); }
    50% { opacity: 1; transform: scale(1.1); }
  }

  .lyrics-placeholder {
    font-size: 1.5rem;
    font-weight: 700;
    color: rgba(255, 255, 255, 0.44);
    margin: 0;
  }

  .lyrics-viewport {
    position: relative;
    width: calc(100% + 120px);
    margin: 0 -60px;
    height: min(64vh, 540px);
    overflow: hidden;
    -webkit-mask-image:
      linear-gradient(180deg, transparent 0%, #000 18%, #000 82%, transparent 100%),
      linear-gradient(90deg, transparent 0%, #000 52px, #000 calc(100% - 52px), transparent 100%);
    -webkit-mask-composite: source-in;
    mask-image:
      linear-gradient(180deg, transparent 0%, #000 18%, #000 82%, transparent 100%),
      linear-gradient(90deg, transparent 0%, #000 52px, #000 calc(100% - 52px), transparent 100%);
    mask-composite: intersect;
    contain: layout;
  }

  .lyrics-stack {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 20px;
    max-width: 760px;
    margin-left: auto;
    padding: 36px 68px 36px 68px;
    will-change: transform;
    transition: transform 0.46s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .lyrics-stack.snap {
    transition: none;
  }

  .st-lyric {
    background: transparent;
    text-align: right;
    font-size: clamp(1.32rem, 2.25vw, 2.05rem);
    font-weight: 800;
    line-height: 1.38;
    letter-spacing: -0.02em;
    color: rgba(255, 255, 255, 0.86);
    opacity: 0.34;
    text-shadow: 0 2px 14px rgba(0, 0, 0, 0.45);
    transform: translate3d(0, 0, 0) scale(0.96);
    transform-origin: right center;
    transition: opacity 0.38s cubic-bezier(0.22, 1, 0.36, 1), transform 0.42s cubic-bezier(0.22, 1, 0.36, 1);
    cursor: pointer;
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    row-gap: 0.12em;
    column-gap: 0.26em;
  }

  .st-lyric.prev {
    opacity: 0.26;
  }

  .st-lyric.far {
    opacity: 0.14;
  }

  .st-lyric.active {
    color: #ffffff;
    opacity: 1;
    transform: translate3d(0, 0, 0) scale(1.04);
    will-change: transform, opacity;
  }

  .sw-word,
  .dh-sw-word {
    position: relative;
    z-index: 0;
    display: inline-block;
    /* Expand paint box above & below so Devanagari/Indic matras, Arabic diacritics, and tall ascenders never clip */
    padding: 0.22em 0.08em 0.18em;
    margin: -0.22em -0.08em -0.18em;
    color: transparent;
    text-shadow: none;
    -webkit-background-clip: text;
    background-clip: text;
    transform-origin: center bottom;
    transform: translate3d(0, 0, 0) scale(1) rotate(0deg);
    transition: transform 0.36s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .sw-word {
    background-image: linear-gradient(
      90deg,
      var(--lg-accent, #ffffff) 0%,
      var(--lg-accent, #ffffff) var(--wp-a, 0%),
      #ffffff var(--wp-b, 0%),
      rgba(255, 255, 255, 0.26) var(--wp-c, 0%),
      rgba(255, 255, 255, 0.26) 100%
    );
  }

  /* True soft per-glyph bloom aligned pixel-for-pixel with .sw-word padding (zero matra offset or box edge!) */
  .sw-word::before,
  .dh-sw-word::before {
    content: attr(data-word);
    position: absolute;
    inset: 0;
    padding: inherit;
    z-index: -1;
    color: transparent;
    pointer-events: none;
    white-space: nowrap;
    overflow: visible;
    opacity: var(--glow-op, 0);
    -webkit-mask-image: linear-gradient(
      90deg,
      #000 0%,
      #000 var(--mask-a, 0%),
      transparent var(--mask-b, 0%)
    );
    mask-image: linear-gradient(
      90deg,
      #000 0%,
      #000 var(--mask-a, 0%),
      transparent var(--mask-b, 0%)
    );
    transition: opacity 0.38s ease;
  }

  .sw-word.sung::before,
  .dh-sw-word.sung::before {
    -webkit-mask-image: none;
    mask-image: none;
  }

  .sw-word::before {
    text-shadow:
      0 0 10px var(--lg-glow, #ffffff),
      0 0 22px var(--lg-glow-soft, rgba(255, 255, 255, 0.38)),
      0 0 36px var(--lg-glow-soft, rgba(255, 255, 255, 0.22));
  }

  /* Live 60Hz JS-driven transform must have zero lag while singing; settles fluidly via CSS when done */
  .sw-word.singing,
  .dh-sw-word.singing {
    will-change: transform;
    transition: none;
  }

  .sw-word.sung,
  .dh-sw-word.sung {
    transition: transform 0.45s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .low-end .sw-word::before,
  .low-end .dh-sw-word::before {
    display: none;
  }

  /* Bottom-left track metadata with readability scrim over bright spectrum bars */
  .stage-track-meta {
    position: absolute;
    left: 28px;
    bottom: 24px;
    z-index: 5;
    max-width: min(560px, 56vw);
    pointer-events: none;
  }

  .meta-scrim {
    position: absolute;
    inset: -24px -36px -24px -28px;
    background: radial-gradient(ellipse at left bottom, rgba(6, 7, 11, 0.88) 0%, rgba(6, 7, 11, 0.52) 55%, rgba(6, 7, 11, 0) 88%);
    z-index: 0;
  }

  .meta-inner {
    position: relative;
    z-index: 1;
  }

  .stage-track-meta h1 {
    margin: 0;
    font-size: clamp(1.45rem, 2.3vw, 2.1rem);
    font-weight: 800;
    letter-spacing: -0.028em;
    color: #ffffff;
    text-shadow: 0 3px 16px rgba(0, 0, 0, 0.72);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .meta-artist {
    margin: 4px 0 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
    font-size: 0.84rem;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.86);
    text-shadow: 0 2px 10px rgba(0, 0, 0, 0.85);
  }

  .meta-sub-row {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .stage-bottom-right {
    position: absolute;
    right: 26px;
    bottom: 28px;
    z-index: 6;
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .offset-pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-radius: 999px;
    background: rgba(10, 12, 18, 0.62);
    border: 1px solid rgba(255, 255, 255, 0.16);
    font-size: 0.72rem;
    color: rgba(255, 255, 255, 0.84);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
  }

  .offset-pill button {
    font-weight: 700;
    color: #fff;
  }

  .chrome-text-btn {
    padding: 6px 13px;
    border-radius: 999px;
    background: rgba(10, 12, 18, 0.62);
    border: 1px solid rgba(255, 255, 255, 0.18);
    font-size: 0.74rem;
    font-weight: 600;
    color: #fff;
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
  }

  .chrome-text-btn:hover {
    background: rgba(255, 255, 255, 0.2);
  }

  .low-end .stage-bg img.album-fallback {
    filter: none;
  }

  .low-end .playing-from-pill,
  .low-end .chrome-icon-btn,
  .low-end .vert-vol,
  .low-end .offset-pill,
  .low-end .chrome-text-btn {
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }

  .low-end .lyrics-stack {
    transition-duration: 0.18s;
  }

  .stage-bg {
    contain: strict;
    transform: translate3d(0, 0, 0);
  }

  .stage-canvas {
    contain: strict;
    transform: translate3d(0, 0, 0);
  }

  .art-frame {
    will-change: transform;
  }

  /* ============================================================
   * Material 3 Expressive: Duotone Horizon Stage (zero blur)
   * Dynamic song-derived tonal palette via inline --dh-d-* / --dh-l-* vars
   * ============================================================ */
  .stage-root.duotone {
    --dh-bg: var(--dh-d-bg, #12150e);
    --dh-bg-rgb: var(--dh-d-bg-rgb, 18, 21, 14);
    --dh-surface: var(--dh-d-surface, #1e2318);
    --dh-surface-hi: var(--dh-d-surface-hi, #293021);
    --dh-ink: var(--dh-d-ink, #f5f4ed);
    --dh-muted: var(--dh-d-muted, rgba(245, 244, 237, 0.56));
    --dh-accent: var(--dh-d-accent, #b5cf6b);
    --dh-accent-ink: var(--dh-d-accent-ink, #13170a);
    --dh-tint-1: var(--dh-d-tint-1, rgba(181, 207, 107, 0.58));
    --dh-tint-2: var(--dh-d-tint-2, rgba(148, 174, 82, 0.40));
    background: var(--dh-bg);
    color: var(--dh-ink);
  }

  :global(:root[data-theme="light"]) .stage-root.duotone {
    --dh-bg: var(--dh-l-bg, #f3f0e7);
    --dh-bg-rgb: var(--dh-l-bg-rgb, 243, 240, 231);
    --dh-surface: var(--dh-l-surface, #e6e1d3);
    --dh-surface-hi: var(--dh-l-surface-hi, #d9d3c1);
    --dh-ink: var(--dh-l-ink, #181b12);
    --dh-muted: var(--dh-l-muted, rgba(24, 27, 18, 0.56));
    --dh-accent: var(--dh-l-accent, #546b2e);
    --dh-accent-ink: var(--dh-l-accent-ink, #ffffff);
    --dh-tint-1: var(--dh-l-tint-1, rgba(84, 107, 46, 0.38));
    --dh-tint-2: var(--dh-l-tint-2, rgba(130, 148, 86, 0.24));
  }

  .dh-bg {
    position: absolute;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    pointer-events: none;
    contain: strict;
    background: var(--dh-bg);
  }

  .dh-bg img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    filter: grayscale(1) contrast(1.22) brightness(0.9);
    transition: opacity 0.45s ease;
  }

  .dh-bg img.portrait {
    object-position: 26% 18%;
    opacity: 0.92;
  }

  .dh-bg img.album-fallback {
    object-position: center;
    opacity: 0.58;
    transform: scale(1.06);
  }

  .dh-tint {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      110deg,
      var(--dh-tint-1) 0%,
      var(--dh-tint-2) 40%,
      rgba(var(--dh-bg-rgb), 0.85) 76%,
      var(--dh-bg) 100%
    );
    mix-blend-mode: multiply;
  }

  :global(:root[data-theme="light"]) .dh-tint {
    background: linear-gradient(
      110deg,
      var(--dh-tint-1) 0%,
      var(--dh-tint-2) 44%,
      rgba(var(--dh-bg-rgb), 0.84) 76%,
      var(--dh-bg) 100%
    );
    mix-blend-mode: normal;
  }

  .dh-fade {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(90deg, rgba(var(--dh-bg-rgb), 0.28) 0%, rgba(var(--dh-bg-rgb), 0.16) 28%, rgba(var(--dh-bg-rgb), 0.72) 56%, var(--dh-bg) 82%),
      linear-gradient(180deg, rgba(var(--dh-bg-rgb), 0.54) 0%, rgba(var(--dh-bg-rgb), 0.0) 28%, rgba(var(--dh-bg-rgb), 0.12) 66%, rgba(var(--dh-bg-rgb), 0.88) 100%);
  }

  :global(:root[data-theme="light"]) .dh-fade {
    background:
      linear-gradient(90deg, rgba(var(--dh-bg-rgb), 0.18) 0%, rgba(var(--dh-bg-rgb), 0.14) 28%, rgba(var(--dh-bg-rgb), 0.76) 56%, var(--dh-bg) 82%),
      linear-gradient(180deg, rgba(var(--dh-bg-rgb), 0.56) 0%, rgba(var(--dh-bg-rgb), 0.0) 28%, rgba(var(--dh-bg-rgb), 0.12) 66%, rgba(var(--dh-bg-rgb), 0.88) 100%);
  }

  .dh-eq {
    position: absolute;
    top: 22px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 4;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 76px;
    pointer-events: none;
  }

  .dh-eq-bar {
    width: clamp(12px, 1.55vw, 22px);
    height: 100%;
    border-radius: 999px;
    background: var(--dh-accent);
    transform-origin: center center;
    will-change: transform;
    opacity: 0.92;
  }

  .dh-top-pill {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    padding: 8px 14px;
    border-radius: 18px;
    background: var(--dh-surface);
    color: var(--dh-ink);
    max-width: min(460px, 40vw);
  }

  .dh-brand-dot {
    width: 10px;
    height: 10px;
    border-radius: 999px;
    background: var(--dh-accent);
    flex-shrink: 0;
  }

  .dh-top-pill .pf-kicker {
    color: var(--dh-muted);
  }

  .dh-top-pill .pf-copy strong {
    color: var(--dh-ink);
  }

  .dh-badge {
    font-size: 0.66rem;
    font-weight: 700;
    padding: 3px 9px;
    border-radius: 999px;
    background: var(--dh-surface-hi);
    color: var(--dh-accent);
    white-space: nowrap;
  }

  .dh-icon-btn {
    width: 40px;
    height: 40px;
    border-radius: 14px;
    display: grid;
    place-items: center;
    background: var(--dh-surface);
    color: var(--dh-ink);
    transition: background 0.16s ease, transform 0.16s ease;
  }

  .dh-icon-btn:hover {
    background: var(--dh-surface-hi);
    transform: scale(1.04);
  }

  .dh-vol {
    position: absolute;
    left: 26px;
    top: 50%;
    transform: translateY(-50%);
    z-index: 6;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 12px 7px;
    border-radius: 999px;
    background: var(--dh-surface);
    color: var(--dh-ink);
  }

  .dh-vol-pct {
    font-size: 0.66rem;
    font-weight: 700;
    color: var(--dh-muted);
    font-variant-numeric: tabular-nums;
  }

  .dh-vert-slider {
    -webkit-appearance: slider-vertical;
    appearance: slider-vertical;
    writing-mode: vertical-lr;
    direction: rtl;
    width: 16px;
    height: 132px;
    accent-color: var(--dh-accent);
    cursor: pointer;
  }

  .dh-lyrics-zone {
    position: absolute;
    top: 118px;
    right: 52px;
    bottom: 136px;
    left: 48%;
    z-index: 4;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    text-align: left;
    min-width: 0;
    overflow: visible;
  }

  .dh-dots span {
    background: var(--dh-accent);
  }

  .dh-lyrics-placeholder {
    font-size: 1.55rem;
    font-weight: 700;
    color: var(--dh-muted);
    margin: 0;
  }

  .dh-lyrics-vp {
    height: 100%;
    max-height: 540px;
  }

  .dh-lyrics-stack {
    align-items: flex-start;
    margin-left: 0;
    margin-right: auto;
    padding: 36px 68px 36px 68px;
    max-width: 760px;
  }

  .dh-lyric {
    text-align: left;
    justify-content: flex-start;
    transform-origin: left center;
    color: var(--dh-ink);
    text-shadow: none;
    opacity: 0.34;
    font-size: clamp(1.38rem, 2.35vw, 2.15rem);
  }

  .dh-lyric.prev {
    opacity: 0.28;
  }

  .dh-lyric.far {
    opacity: 0.14;
  }

  .dh-lyric.active {
    color: var(--dh-accent);
    opacity: 1;
    transform: translate3d(0, 0, 0) scale(1.03);
  }

  .dh-sw-word {
    background-image: linear-gradient(
      90deg,
      var(--dh-accent) 0%,
      var(--dh-accent) var(--wp-a, 0%),
      #ffffff var(--wp-b, 0%),
      var(--dh-muted) var(--wp-c, 0%),
      var(--dh-muted) 100%
    );
  }

  .dh-sw-word::before {
    text-shadow:
      0 0 10px var(--dh-accent),
      0 0 22px var(--dh-tint-1, var(--dh-accent)),
      0 0 36px var(--dh-tint-2, var(--dh-accent));
  }

  :global(:root[data-theme="light"]) .dh-sw-word {
    background-image: linear-gradient(
      90deg,
      var(--dh-accent) 0%,
      var(--dh-accent) var(--wp-a, 0%),
      var(--dh-accent) var(--wp-b, 0%),
      var(--dh-muted) var(--wp-c, 0%),
      var(--dh-muted) 100%
    );
  }

  :global(:root[data-theme="light"]) .dh-sw-word::before {
    text-shadow: 0 0 10px var(--dh-tint-1, var(--dh-accent));
  }

  .dh-meta {
    position: absolute;
    left: 28px;
    bottom: 24px;
    z-index: 5;
    display: flex;
    align-items: flex-end;
    gap: 16px;
    max-width: min(420px, 30vw);
    pointer-events: none;
  }

  .dh-art {
    width: clamp(96px, 10.5vw, 156px);
    aspect-ratio: 1 / 1;
    border-radius: 16px;
    overflow: hidden;
    flex-shrink: 0;
    border: 2px solid var(--dh-accent);
    background: var(--dh-surface);
    transition: transform 0.12s ease-out;
    will-change: transform;
  }

  .dh-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .dh-meta-copy {
    min-width: 0;
    padding-bottom: 4px;
  }

  .dh-meta-copy h1 {
    margin: 0;
    font-size: clamp(1.35rem, 2.15vw, 1.95rem);
    font-weight: 800;
    letter-spacing: -0.025em;
    color: var(--dh-ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dh-meta-artist {
    margin: 4px 0 0;
    font-size: 0.92rem;
    font-weight: 600;
    color: var(--dh-accent);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dh-meta-album {
    margin: 2px 0 0;
    font-size: 0.78rem;
    color: var(--dh-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dh-controls {
    position: absolute;
    left: 50%;
    bottom: 24px;
    transform: translateX(-50%);
    z-index: 6;
    width: min(410px, 34vw);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
  }

  .dh-seek-row {
    width: 100%;
    display: grid;
    grid-template-columns: 38px 1fr 42px;
    align-items: center;
    gap: 10px;
    font-size: 0.72rem;
    font-weight: 600;
    color: var(--dh-muted);
    font-variant-numeric: tabular-nums;
  }

  .dh-wave-seek {
    position: relative;
    height: 22px;
    display: flex;
    align-items: center;
    background: transparent;
    cursor: pointer;
  }

  .dh-wave-track {
    position: absolute;
    left: 0;
    right: 0;
    height: 4px;
    border-radius: 999px;
    background: var(--dh-surface-hi);
  }

  .dh-wave-fill {
    position: absolute;
    left: 0;
    right: 0;
    height: 4px;
    border-radius: 999px;
    background: var(--dh-accent);
    will-change: clip-path;
    pointer-events: none;
  }

  .dh-wave-seek.playing .dh-wave-fill {
    height: 12px;
    border-radius: 0;
    background-color: var(--dh-accent);
    -webkit-mask-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='32' height='12' viewBox='0 0 32 12'%3E%3Cpath d='M0 6 Q8 0 16 6 T32 6' fill='none' stroke='black' stroke-width='3' stroke-linecap='round'/%3E%3C/svg%3E");
    mask-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='32' height='12' viewBox='0 0 32 12'%3E%3Cpath d='M0 6 Q8 0 16 6 T32 6' fill='none' stroke='black' stroke-width='3' stroke-linecap='round'/%3E%3C/svg%3E");
    -webkit-mask-repeat: repeat-x;
    mask-repeat: repeat-x;
    -webkit-mask-size: 32px 12px;
    mask-size: 32px 12px;
    animation: dhWaveFlow 1.35s linear infinite;
  }

  @keyframes dhWaveFlow {
    from {
      -webkit-mask-position-x: 0;
      mask-position-x: 0;
    }
    to {
      -webkit-mask-position-x: 32px;
      mask-position-x: 32px;
    }
  }

  .dh-thumb {
    width: 4px;
    height: 16px;
    border-radius: 999px;
    background: var(--dh-accent);
    transform: translateX(-50%);
    pointer-events: none;
  }

  .dh-transport {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .dh-t-btn {
    position: relative;
    width: 34px;
    height: 34px;
    border-radius: 999px;
    display: grid;
    place-items: center;
    color: var(--dh-muted);
    background: transparent;
    transition: color 0.14s ease, background 0.14s ease;
  }

  .dh-t-btn:hover,
  .dh-t-btn.active {
    color: var(--dh-ink);
    background: var(--dh-surface-hi);
  }

  .dh-play-btn {
    width: 52px;
    height: 52px;
    border-radius: 999px;
    display: grid;
    place-items: center;
    background: var(--dh-accent);
    color: var(--dh-accent-ink);
    transition: border-radius 0.22s cubic-bezier(0.22, 1, 0.36, 1), transform 0.16s ease;
  }

  .dh-play-btn.is-playing {
    border-radius: 16px;
  }

  .dh-play-btn:hover {
    transform: scale(1.05);
  }

  .dh-pill-btn {
    padding: 7px 13px;
    border-radius: 999px;
    background: var(--dh-surface);
    color: var(--dh-ink);
    font-size: 0.74rem;
    font-weight: 600;
    transition: background 0.14s ease;
  }

  .dh-pill-btn:hover {
    background: var(--dh-surface-hi);
  }

  .dh-offset-pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    border-radius: 999px;
    background: var(--dh-surface);
    font-size: 0.72rem;
    color: var(--dh-muted);
  }

  .dh-offset-pill button {
    font-weight: 700;
    color: var(--dh-ink);
  }

  @media (max-width: 1120px) {
    .dh-controls {
      width: min(360px, 38vw);
    }
    .dh-meta {
      max-width: 34vw;
    }
    .dh-art {
      width: 96px;
    }
  }

  @media (max-width: 900px) {
    .dh-eq {
      display: none;
    }
    .dh-lyrics-zone {
      left: 84px;
      right: 24px;
      top: 84px;
      bottom: 196px;
      align-items: center;
      text-align: center;
    }
    .dh-lyrics-stack,
    .dh-lyric {
      align-items: center;
      justify-content: center;
      text-align: center;
    }
    .dh-controls {
      width: calc(100% - 48px);
      bottom: 16px;
    }
    .dh-meta {
      display: none;
    }
  }

  @media (max-width: 900px) {
    .stage-grid {
      grid-template-columns: 1fr;
      padding: 80px 24px 130px;
      gap: 20px;
    }
    .lyrics-zone {
      align-items: center;
      text-align: center;
      padding-left: 0;
    }
    .lyrics-stack,
    .st-lyric {
      align-items: center;
      justify-content: center;
      text-align: center;
    }
    .stage-controls {
      margin-left: 0;
    }
  }

  /* Now Playing Settings Side Drawer */
  .drawer-active {
    background: var(--lg-accent, var(--dh-accent, rgba(255, 255, 255, 0.24))) !important;
    color: #0b0b10 !important;
    border-color: transparent !important;
  }

  .np-pop-scrim {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: transparent;
  }

  .np-popover {
    position: fixed;
    top: 66px;
    right: 22px;
    width: min(326px, calc(100vw - 32px));
    max-height: calc(100vh - 96px);
    padding: 16px;
    border-radius: 22px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow-y: auto;
    /* True frosted Liquid Glass styling (default glass theme) */
    background: linear-gradient(
      155deg,
      rgba(255, 255, 255, 0.16) 0%,
      rgba(255, 255, 255, 0.06) 46%,
      color-mix(in srgb, var(--lg-accent, #7c9cff) 14%, rgba(18, 20, 30, 0.34)) 100%
    );
    backdrop-filter: blur(34px) saturate(185%);
    -webkit-backdrop-filter: blur(34px) saturate(185%);
    border: 1px solid rgba(255, 255, 255, 0.24);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.34),
      inset 0 -1px 0 rgba(255, 255, 255, 0.08),
      0 24px 60px rgba(0, 0, 0, 0.44);
    color: #f5f5f7;
    animation: npPopIn 0.16s cubic-bezier(0.22, 1, 0.36, 1);
  }

  /* Material 3 Duotone Horizon — adopts exact dynamic song color theme */
  .stage-root.duotone .np-popover {
    background: var(--dh-d-surface, #1d1e24);
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    border: 1px solid color-mix(in srgb, var(--dh-d-accent, #b5c4ff) 24%, transparent);
    box-shadow: 0 22px 52px rgba(0, 0, 0, 0.46);
    color: var(--dh-d-ink, #f4f4f6);
  }

  .stage-root.duotone .np-drawer-head p,
  .stage-root.duotone .np-sec-title,
  .stage-root.duotone .np-trigger-label,
  .stage-root.duotone .np-row small {
    color: var(--dh-d-muted, rgba(244, 244, 246, 0.65));
  }

  .stage-root.duotone .np-drawer-section {
    border-top-color: color-mix(in srgb, var(--dh-d-ink, #fff) 10%, transparent);
  }

  .stage-root.duotone .np-drawer-close,
  .stage-root.duotone .np-provider-trigger,
  .stage-root.duotone .np-mini-btn,
  .stage-root.duotone .np-source-badge {
    background: var(--dh-d-surface-hi, rgba(255, 255, 255, 0.1));
    border-color: color-mix(in srgb, var(--dh-d-accent, #b5c4ff) 18%, transparent);
    color: var(--dh-d-ink, #f4f4f6);
  }

  .stage-root.duotone .np-provider-drawer {
    background: color-mix(in srgb, var(--dh-d-bg, #111) 70%, var(--dh-d-surface-hi, #262830));
    border-color: color-mix(in srgb, var(--dh-d-accent, #b5c4ff) 20%, transparent);
  }

  .stage-root.duotone .np-provider-opt {
    color: var(--dh-d-ink, #f4f4f6);
  }

  .stage-root.duotone .np-provider-opt:hover {
    background: var(--dh-d-surface-hi, rgba(255, 255, 255, 0.1));
  }

  .stage-root.duotone .np-provider-opt.active,
  .stage-root.duotone .drawer-active {
    background: var(--dh-d-accent, #b5c4ff) !important;
    color: var(--dh-d-accent-ink, #111318) !important;
  }

  .stage-root.duotone .np-switch.on {
    background: var(--dh-d-accent, #b5c4ff);
  }

  .stage-root.duotone .np-switch.on::after {
    background: var(--dh-d-accent-ink, #111318);
  }

  :global(:root[data-theme="light"]) .stage-root.duotone .np-popover {
    background: var(--dh-l-surface, #f2f3f7);
    border-color: color-mix(in srgb, var(--dh-l-accent, #4a63b5) 24%, transparent);
    color: var(--dh-l-ink, #16181f);
  }

  :global(:root[data-theme="light"]) .stage-root.duotone .np-drawer-head p,
  :global(:root[data-theme="light"]) .stage-root.duotone .np-sec-title,
  :global(:root[data-theme="light"]) .stage-root.duotone .np-trigger-label,
  :global(:root[data-theme="light"]) .stage-root.duotone .np-row small {
    color: var(--dh-l-muted, rgba(22, 24, 31, 0.65));
  }

  :global(:root[data-theme="light"]) .stage-root.duotone .np-drawer-section {
    border-top-color: color-mix(in srgb, var(--dh-l-ink, #111) 12%, transparent);
  }

  :global(:root[data-theme="light"]) .stage-root.duotone .np-drawer-close,
  :global(:root[data-theme="light"]) .stage-root.duotone .np-provider-trigger,
  :global(:root[data-theme="light"]) .stage-root.duotone .np-mini-btn,
  :global(:root[data-theme="light"]) .stage-root.duotone .np-source-badge {
    background: var(--dh-l-surface-hi, rgba(0, 0, 0, 0.06));
    border-color: color-mix(in srgb, var(--dh-l-accent, #4a63b5) 20%, transparent);
    color: var(--dh-l-ink, #16181f);
  }

  :global(:root[data-theme="light"]) .stage-root.duotone .np-provider-drawer {
    background: var(--dh-l-bg, #ffffff);
    border-color: color-mix(in srgb, var(--dh-l-accent, #4a63b5) 20%, transparent);
  }

  :global(:root[data-theme="light"]) .stage-root.duotone .np-provider-opt {
    color: var(--dh-l-ink, #16181f);
  }

  :global(:root[data-theme="light"]) .stage-root.duotone .np-provider-opt.active,
  :global(:root[data-theme="light"]) .stage-root.duotone .drawer-active {
    background: var(--dh-l-accent, #4a63b5) !important;
    color: var(--dh-l-accent-ink, #ffffff) !important;
  }

  :global(:root[data-theme="light"]) .stage-root.duotone .np-switch.on {
    background: var(--dh-l-accent, #4a63b5);
  }

  :global(:root[data-theme="light"]) .stage-root.duotone .np-switch.on::after {
    background: var(--dh-l-accent-ink, #ffffff);
  }

  :global(:root[data-win10="true"]) .np-popover,
  :global(.low-end) .np-popover {
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    background: rgba(16, 17, 24, 0.96);
  }

  @keyframes npPopIn {
    from {
      transform: translate3d(0, -8px, 0) scale(0.97);
      opacity: 0;
    }
    to {
      transform: translate3d(0, 0, 0) scale(1);
      opacity: 1;
    }
  }

  .np-drawer-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .np-drawer-head h3 {
    margin: 0;
    font-size: 1.05rem;
    font-weight: 700;
  }

  .np-drawer-head p {
    margin: 2px 0 0;
    font-size: 0.74rem;
    color: rgba(245, 245, 247, 0.62);
  }

  .np-drawer-close {
    width: 30px;
    height: 30px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: rgba(255, 255, 255, 0.08);
    color: #f5f5f7;
    cursor: pointer;
  }

  .np-drawer-section {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-top: 14px;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
  }

  .np-sec-title {
    font-size: 0.68rem;
    font-weight: 700;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: rgba(245, 245, 247, 0.52);
  }

  .np-field {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .np-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 0.82rem;
  }

  .np-row small {
    display: block;
    font-size: 0.7rem;
    color: rgba(245, 245, 247, 0.55);
    margin-top: 1px;
  }

  .np-select-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .np-provider-trigger {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 12px;
    border-radius: 12px;
    border: 1px solid rgba(255, 255, 255, 0.15);
    background: rgba(255, 255, 255, 0.08);
    color: #f5f5f7;
    text-align: left;
    cursor: pointer;
    transition: background 0.14s ease, border-color 0.14s ease;
  }

  .np-provider-trigger:hover,
  .np-provider-trigger.open {
    background: rgba(255, 255, 255, 0.13);
    border-color: rgba(255, 255, 255, 0.26);
  }

  .np-provider-trigger-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 1px;
  }

  .np-trigger-label {
    font-size: 0.66rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: rgba(245, 245, 247, 0.56);
  }

  .np-provider-trigger-text strong {
    font-size: 0.82rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .np-chevron {
    flex-shrink: 0;
    opacity: 0.72;
    transition: transform 0.18s ease;
  }

  .np-chevron.rotated {
    transform: rotate(180deg);
  }

  .np-refresh-btn {
    height: 44px;
    width: 38px;
    padding: 0;
    display: grid;
    place-items: center;
    border-radius: 12px;
  }

  .np-provider-drawer {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 210px;
    overflow-y: auto;
    padding: 6px;
    border-radius: 13px;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid rgba(255, 255, 255, 0.11);
    animation: npPopIn 0.14s ease;
  }

  .np-provider-opt {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 7px 10px;
    border-radius: 9px;
    border: 1px solid transparent;
    background: transparent;
    color: rgba(245, 245, 247, 0.86);
    font-size: 0.8rem;
    text-align: left;
    cursor: pointer;
    transition: background 0.12s ease, color 0.12s ease;
  }

  .np-provider-opt:hover {
    background: rgba(255, 255, 255, 0.1);
    color: #fff;
  }

  .np-provider-opt.active {
    background: var(--lg-accent, var(--dh-accent, rgba(124, 156, 255, 0.85)));
    color: #0b0b10;
    font-weight: 700;
  }

  .np-check {
    font-size: 0.78rem;
    font-weight: 800;
  }

  .np-mini-btn {
    height: 32px;
    padding: 0 11px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: rgba(255, 255, 255, 0.08);
    color: #f5f5f7;
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
    white-space: nowrap;
  }

  .np-mini-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.16);
  }

  .np-mini-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .np-source-badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.72rem;
    color: rgba(245, 245, 247, 0.72);
    padding: 4px 10px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.07);
    border: 1px solid rgba(255, 255, 255, 0.12);
    align-self: flex-start;
  }

  .np-switch {
    position: relative;
    width: 40px;
    height: 22px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.18);
    background: rgba(255, 255, 255, 0.12);
    padding: 0;
    cursor: pointer;
    flex-shrink: 0;
    transition: background 0.16s ease;
  }

  .np-switch.on {
    background: var(--lg-accent, var(--dh-accent, #7c9cff));
    border-color: transparent;
  }

  .np-switch::after {
    content: "";
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 999px;
    background: #fff;
    transition: transform 0.16s ease;
  }

  .np-switch.on::after {
    transform: translateX(18px);
  }

  .np-offset-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .np-quick-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
</style>
