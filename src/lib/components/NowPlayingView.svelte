<script lang="ts">
  import { onMount } from "svelte";
  import { findActiveLineIndex, wordSweepProgress } from "../lyricsSync";
  import type { ColorPalette, LyricsTrack, TrackInfo } from "../types";
  import type { RepeatMode } from "../playbackOrder";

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
    lowEndMode,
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
    onOpenLyrics,
    onOpenCinemaStage,
    onToggleFullscreen,
    onExit,
    formatMs,
  }: Props = $props();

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
      if (isPlaying && !isSeekingBar) {
        controlsVisible = false;
      }
    }, 2600);
  }

  $effect(() => {
    if (!isPlaying) {
      controlsVisible = true;
      if (hideTimer) window.clearTimeout(hideTimer);
    } else {
      revealControls();
    }
  });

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

    const measure = () => {
      const canvas = canvasEl;
      const stage = stageEl;
      if (!canvas || !stage) return;
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      const w = Math.max(1, Math.round(stage.clientWidth));
      const h = Math.max(1, Math.round(stage.clientHeight));
      stageW = w;
      stageH = h;
      if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
        canvas.width = Math.round(w * dpr);
        canvas.height = Math.round(h * dpr);
        cachedGrad = null;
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

      const canvas = canvasEl;
      if (!canvas) return;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;

      const dpr = Math.min(2, window.devicePixelRatio || 1);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, stageW, stageH);

      const activePlay = isPlaying && !paused;
      const atk = activePlay ? 0.28 : 0.08;
      smoothBass += ((activePlay ? bass : 0) - smoothBass) * atk;
      smoothMid += ((activePlay ? mid : 0) - smoothMid) * atk;
      smoothHigh += ((activePlay ? high : 0) - smoothHigh) * atk;
      smoothBeat += ((activePlay ? beat : 0) - smoothBeat) * (activePlay ? 0.34 : 0.1);
      phase += activePlay ? 0.02 + smoothBass * 0.026 : 0.004;

      if (!cachedGrad || cachedGradKey !== gradKey || cachedGradW !== stageW) {
        const g = ctx.createLinearGradient(0, 0, stageW, 0);
        g.addColorStop(0.0, palette.hexes[0] ?? "#f5f5f7");
        g.addColorStop(0.5, palette.hexes[1] ?? "#c8d0dc");
        g.addColorStop(1.0, palette.hexes[2] ?? palette.hexes[0] ?? "#f5f5f7");
        cachedGrad = g;
        cachedGradKey = gradKey;
        cachedGradW = stageW;
      }

      const specLen = spectrum.length;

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
  onkeydown={revealControls}
/>

<section
  class="stage-root"
  class:controls-hidden={!controlsVisible}
  class:low-end={lowEndMode}
  bind:this={stageEl}
  aria-label="Now Playing Stage"
>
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
      {#if onToggleFullscreen}
        <button
          type="button"
          class="chrome-icon-btn"
          onclick={onToggleFullscreen}
          title={isFullscreen ? "Exit Fullscreen" : "Enter Fullscreen"}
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
                {#if isActive && line.words.length > 0 && !isPlain}
                  {#each line.words as word, wi (wi)}
                    {@const wp = wordSweepProgress(word, effPosMs)}
                    <span class="sw-word" style={`--wp: ${(wp * 100).toFixed(1)}%;`}>{word.text}</span>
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
    width: 100%;
    height: min(62vh, 520px);
    overflow: hidden;
    -webkit-mask-image: linear-gradient(180deg, transparent 0%, black 18%, black 80%, transparent 100%);
    mask-image: linear-gradient(180deg, transparent 0%, black 18%, black 80%, transparent 100%);
    contain: layout paint;
  }

  .lyrics-stack {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 18px;
    max-width: 680px;
    margin-left: auto;
    padding: 8px 4px 8px 16px;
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
    line-height: 1.24;
    letter-spacing: -0.025em;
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
    gap: 0.26em;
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

  .sw-word {
    display: inline-block;
    color: transparent;
    background-image: linear-gradient(
      90deg,
      #ffffff 0%,
      #ffffff var(--wp, 0%),
      rgba(255, 255, 255, 0.42) var(--wp, 0%),
      rgba(255, 255, 255, 0.42) 100%
    );
    -webkit-background-clip: text;
    background-clip: text;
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
</style>
