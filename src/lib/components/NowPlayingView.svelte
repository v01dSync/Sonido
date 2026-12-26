<script lang="ts">
  import type { ColorPalette, LyricsTrack, TrackInfo } from "../types";
  import type { RepeatMode } from "../playbackOrder";

  interface Props {
    currentTrack: TrackInfo | null;
    coverUrl: string;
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
    lowEndMode: boolean;
    uiStyle?: "glass" | "solid";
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
    onOpenLyrics: () => void;
    onOpenCinemaStage: () => void;
    formatMs: (ms: number) => string;
  }

  let {
    currentTrack,
    coverUrl,
    sonidoLogo,
    palette,
    isPlaying,
    isBuffering,
    positionMs,
    durationMs,
    sampleRate,
    audioQuality,
    beat,
    spectrum,
    activeLyricText,
    lowEndMode,
    uiStyle = "glass",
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
    onOpenLyrics,
    onOpenCinemaStage,
    formatMs,
  }: Props = $props();

  let prevNonZeroVolume = 0.8;
  $effect(() => {
    if (volume > 0.02) {
      prevNonZeroVolume = volume;
    }
  });

  function toggleMute() {
    if (volume <= 0.01) {
      onVolumeChange(prevNonZeroVolume > 0.02 ? prevNonZeroVolume : 0.8);
    } else {
      onVolumeChange(0);
    }
  }

  const isSolid = $derived(uiStyle === "solid");
  const npTint = $derived(palette.hexes[0] ?? "var(--accent-brand)");
  const progressRatio = $derived(durationMs > 0 ? Math.min(1, Math.max(0, positionMs / durationMs)) : 0);

  // Clean symmetric monochrome waveform envelope shaped lightly by live audio spectrum
  const waveBars = $derived.by(() => {
    const count = 48;
    const arr: number[] = [];
    for (let i = 0; i < count; i++) {
      const staticShape =
        0.24 +
        0.34 * Math.abs(Math.sin(i * 0.42 + 0.6)) +
        0.2 * Math.abs(Math.cos(i * 0.21));
      const specVal = spectrum.length > 0 ? spectrum[i % spectrum.length] ?? 0 : 0;
      const energy = isPlaying && !lowEndMode ? Math.min(1, staticShape * 0.72 + specVal * 0.48) : staticShape * 0.76;
      arr.push(Math.max(0.14, Math.min(1, energy)));
    }
    return arr;
  });

  const eqBars = $derived.by(() => {
    const count = 24;
    const out: number[] = [];
    for (let i = 0; i < count; i++) {
      const val = spectrum[i] ?? 0.08;
      out.push(isPlaying ? Math.max(0.08, Math.min(1, val * 1.15)) : 0.08);
    }
    return out;
  });

  function handleWaveClick(e: MouseEvent) {
    if (!durationMs) return;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    onSeekCommitMs(Math.round(ratio * durationMs));
  }
</script>

<section class="np-root" class:low-end={lowEndMode} class:solid-mode={isSolid}>
  <div
    class="np-glass-card"
    style={isSolid
      ? `background: linear-gradient(160deg, color-mix(in srgb, ${npTint} 26%, var(--bg-card)) 0%, var(--bg-card) 68%);`
      : `background: linear-gradient(145deg, color-mix(in srgb, ${npTint} 14%, var(--bg-glass)) 0%, var(--bg-glass) 60%);`}
  >
    <div class="np-artwork-col">
      <div
        class="np-art-frame"
        style={!lowEndMode && isPlaying ? `transform: scale(${1 + beat * 0.018});` : ""}
      >
        <img src={coverUrl || sonidoLogo} alt={currentTrack?.title || "Sonido"} decoding="async" />
      </div>
    </div>

    <div class="np-controls-col">
      <div class="np-header">
        <span class="np-kicker">NOW PLAYING</span>
        <div class="np-badges">
          <span class="glass-chip">
            {#if isBuffering}
              Buffering...
            {:else if audioQuality}
              {audioQuality}
            {:else if currentTrack}
              Output · {(sampleRate / 1000).toFixed(1)} kHz
            {:else}
              No Audio Loaded
            {/if}
          </span>
          {#if currentTrack?.cached}
            <span class="glass-chip">Downloaded</span>
          {/if}
        </div>
      </div>

      <div class="np-title-block">
        <h1>{currentTrack ? currentTrack.title : "Nothing playing"}</h1>
        <p>
          {#if currentTrack}
            {currentTrack.artist}{currentTrack.album ? ` — ${currentTrack.album}` : ""}
          {:else}
            Pick a track from Discover or Queue to begin playback.
          {/if}
        </p>
      </div>

      {#if activeLyricText}
        <button type="button" class="np-lyric-pill" onclick={onOpenLyrics}>
          <span>{activeLyricText}</span>
        </button>
      {/if}

      <!-- Liquid Glass Waveform Scrubber / Material 3 Expressive Thick Pill Slider -->
      <div class="wave-block">
        {#if isSolid}
          <div
            class="m3-seek-track"
            role="slider"
            tabindex="0"
            aria-label="Seek position"
            aria-valuemin="0"
            aria-valuemax={Math.max(1, durationMs)}
            aria-valuenow={positionMs}
            onclick={handleWaveClick}
            onkeydown={(e) => {
              if (e.key === "ArrowRight") onSeekCommitMs(Math.min(durationMs, positionMs + 5000));
              if (e.key === "ArrowLeft") onSeekCommitMs(Math.max(0, positionMs - 5000));
            }}
          >
            <div class="m3-seek-fill" style={`width: ${(progressRatio * 100).toFixed(2)}%;`}></div>
            <span class="m3-seek-thumb" style={`left: ${(progressRatio * 100).toFixed(2)}%;`}></span>
          </div>
        {:else}
          <button
            type="button"
            class="wave-track"
            aria-label="Seek position"
            onclick={handleWaveClick}
          >
            {#each waveBars as h, idx (idx)}
              {@const barPos = (idx + 0.5) / waveBars.length}
              <span
                class="wave-bar"
                class:played={barPos <= progressRatio}
                style={`transform: scaleY(${h.toFixed(3)});`}
              ></span>
            {/each}
          </button>
        {/if}

        <div class="wave-times">
          <span>{formatMs(positionMs)}</span>
          <span>{durationMs > 0 ? `-${formatMs(Math.max(0, durationMs - positionMs))}` : "0:00"}</span>
        </div>
      </div>

      <!-- Frosted Glass Transport Controls -->
      <div class="np-transport">
        <button
          type="button"
          class="glass-circle"
          class:active={shuffleEnabled}
          aria-pressed={shuffleEnabled}
          onclick={onToggleShuffle}
          title={shuffleEnabled ? "Shuffle: On" : "Shuffle: Off"}
        >
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>

        <button type="button" class="glass-circle" onclick={onPrev} title="Previous">
          <svg viewBox="0 0 24 24" width="18" height="18" fill="currentColor">
            <path d="M6 6h2v12H6zm3.5 6 9-6v12z" />
          </svg>
        </button>

        <button type="button" class="glass-play-pill" class:playing={isPlaying} onclick={onTogglePlay}>
          {#if isPlaying}
            <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor">
              <path d="M7 5h3.5v14H7zm6.5 0H17v14h-3.5z" />
            </svg>
            <span>Pause</span>
          {:else}
            <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor">
              <path d="M8 5v14l11-7z" />
            </svg>
            <span>Play</span>
          {/if}
        </button>

        <button type="button" class="glass-circle" onclick={onNext} title="Next">
          <svg viewBox="0 0 24 24" width="18" height="18" fill="currentColor">
            <path d="M16 6h2v12h-2zM5.5 18l9-6-9-6z" />
          </svg>
        </button>

        <button
          type="button"
          class="glass-circle repeat-btn"
          class:active={repeatMode !== "off"}
          aria-label={`Repeat: ${repeatMode}`}
          onclick={onCycleRepeat}
          title={repeatMode === "one" ? "Repeat: One" : repeatMode === "all" ? "Repeat: All" : "Repeat: Off"}
        >
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2">
            <path d="m17 2 4 4-4 4" stroke-linecap="round" stroke-linejoin="round" />
            <path d="M3 11v-1a4 4 0 0 1 4-4h14" stroke-linecap="round" stroke-linejoin="round" />
            <path d="m7 22-4-4 4-4" stroke-linecap="round" stroke-linejoin="round" />
            <path d="M21 13v1a4 4 0 0 1-4 4H3" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
          {#if repeatMode === "one"}
            <span class="repeat-one-badge">1</span>
          {/if}
        </button>

        <button
          type="button"
          class="glass-circle"
          class:active={autoQueueEnabled}
          aria-pressed={autoQueueEnabled}
          onclick={onToggleAutoQueue}
          title={autoQueueEnabled ? "Auto-Add YTM & Spotify Songs: On" : "Auto-Add YTM & Spotify Songs: Off"}
        >
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M18.178 8c5.096 0 5.096 8 0 8-5.095 0-7.133-8-12.739-8-4.585 0-4.585 8 0 8 5.606 0 7.644-8 12.74-8z" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>

        <button type="button" class="glass-circle" onclick={onStop} title="Stop">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor">
            <rect x="6" y="6" width="12" height="12" rx="2" />
          </svg>
        </button>

        <button type="button" class="glass-pill-btn" onclick={onOpenLyrics}>Lyrics</button>
        <button type="button" class="glass-pill-btn" onclick={onOpenCinemaStage}>Cinema Stage</button>
      </div>

      <!-- Volume Slider Control -->
      <div class="np-volume-row">
        <button
          type="button"
          class="np-vol-btn"
          onclick={toggleMute}
          title={volume <= 0.01 ? "Unmute" : "Mute"}
          aria-label={volume <= 0.01 ? "Unmute" : "Mute"}
        >
          <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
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
        <input
          class="np-vol-slider"
          type="range"
          min="0"
          max="1"
          step="0.01"
          value={volume}
          aria-label="Volume"
          oninput={(e) => onVolumeChange(Number((e.currentTarget as HTMLInputElement).value))}
        />
        <span class="np-vol-pct">{Math.round(volume * 100)}%</span>
      </div>

      <!-- Subtle Monochrome Frosted Spectrum Strip -->
      <div class="spectrum-strip" aria-hidden="true">
        {#each eqBars as val, idx (idx)}
          <span class="spec-bar" style={`transform: scaleY(${val.toFixed(3)});`}></span>
        {/each}
      </div>
    </div>
  </div>
</section>

<style>
  .np-root {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 100%;
    padding: 8px 4px 20px;
  }

  .np-glass-card {
    width: min(980px, 100%);
    display: grid;
    grid-template-columns: minmax(250px, 340px) 1fr;
    gap: 32px;
    align-items: center;
    padding: 28px;
    border-radius: 30px;
    background: var(--bg-glass);
    backdrop-filter: var(--glass-blur);
    -webkit-backdrop-filter: var(--glass-blur);
    border: 1px solid var(--glass-border);
    box-shadow: var(--glass-shadow);
  }

  .np-artwork-col {
    display: flex;
    justify-content: center;
  }

  .np-art-frame {
    width: 100%;
    aspect-ratio: 1 / 1;
    max-width: 330px;
    border-radius: 24px;
    overflow: hidden;
    border: 1px solid var(--glass-border);
    box-shadow: var(--glass-shadow);
    transition: transform 0.16s ease-out;
  }

  .np-art-frame img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .np-controls-col {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }

  .np-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
  }

  .np-kicker {
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.12em;
    color: var(--text-muted);
  }

  .np-badges {
    display: flex;
    gap: 6px;
  }

  .glass-chip {
    padding: 4px 10px;
    border-radius: 999px;
    font-size: 0.72rem;
    font-weight: 500;
    background: var(--bg-glass-pill);
    border: 1px solid var(--glass-border);
    color: var(--text-secondary);
  }

  .np-title-block h1 {
    margin: 0;
    font-size: 1.85rem;
    font-weight: 700;
    letter-spacing: -0.028em;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .np-title-block p {
    margin: 4px 0 0;
    font-size: 0.92rem;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .np-lyric-pill {
    align-self: flex-start;
    max-width: 100%;
    border: 1px solid var(--glass-border);
    background: var(--bg-glass-pill);
    color: var(--text-primary);
    border-radius: 14px;
    padding: 8px 14px;
    font-size: 0.84rem;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .wave-block {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .wave-track {
    width: 100%;
    height: 44px;
    padding: 0;
    border: none;
    background: transparent;
    display: grid;
    grid-template-columns: repeat(48, 1fr);
    align-items: center;
    gap: 3px;
    cursor: pointer;
  }

  .wave-bar {
    width: 100%;
    height: 100%;
    min-height: 5px;
    border-radius: 999px;
    background: var(--slider-track);
    transform-origin: center;
    will-change: transform;
    transition: background 0.14s ease;
  }

  .wave-bar.played {
    background: var(--slider-fill);
  }

  .wave-times {
    display: flex;
    justify-content: space-between;
    font-size: 0.74rem;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .np-transport {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }

  .glass-circle {
    position: relative;
    width: 44px;
    height: 44px;
    border-radius: 999px;
    border: 1px solid var(--glass-border);
    background: var(--bg-glass-pill);
    color: var(--text-primary);
    display: grid;
    place-items: center;
    cursor: pointer;
    transition: background 0.14s ease, transform 0.12s ease, border-color 0.14s ease, color 0.14s ease;
  }

  .glass-circle:hover {
    background: var(--bg-card-hover);
    transform: translateY(-1px);
  }

  .glass-circle.active {
    background: var(--accent);
    color: var(--accent-contrast);
    border-color: transparent;
  }

  .repeat-one-badge {
    position: absolute;
    font-size: 0.62rem;
    font-weight: 800;
    line-height: 1;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    pointer-events: none;
  }

  .glass-play-pill {
    height: 46px;
    padding: 0 24px;
    border-radius: 999px;
    border: none;
    background: var(--accent);
    color: var(--accent-contrast);
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 0.9rem;
    font-weight: 600;
    cursor: pointer;
    box-shadow: var(--glass-shadow-soft);
    transition: transform 0.12s ease, opacity 0.12s ease;
  }

  .glass-play-pill:hover {
    transform: translateY(-1px);
    opacity: 0.93;
  }

  .glass-pill-btn {
    height: 40px;
    padding: 0 15px;
    border-radius: 999px;
    border: 1px solid var(--glass-border);
    background: var(--bg-glass-pill);
    color: var(--text-primary);
    font-size: 0.8rem;
    font-weight: 500;
    cursor: pointer;
    transition: background 0.14s ease;
  }

  .glass-pill-btn:hover {
    background: var(--bg-card-hover);
  }

  .spectrum-strip {
    height: 28px;
    display: grid;
    grid-template-columns: repeat(24, 1fr);
    align-items: end;
    gap: 4px;
    padding-top: 6px;
    opacity: 0.65;
  }

  .spec-bar {
    height: 100%;
    border-radius: 999px;
    background: var(--text-primary);
    min-height: 3px;
    transform-origin: bottom;
    will-change: transform;
  }

  .np-volume-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 12px;
    border-radius: 999px;
    background: var(--bg-glass-pill);
    border: 1px solid var(--glass-border);
    max-width: 280px;
  }

  /* Material 3 Expressive (SOLID_EXPRESSIVE) overrides matching Sonido-Mobile */
  .np-root.solid-mode .np-glass-card {
    border-radius: 34px;
    border-color: var(--glass-border-strong);
    box-shadow: none;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }

  .np-root.solid-mode .np-art-frame {
    border-radius: 26px;
    border: none;
    box-shadow: none;
  }

  .np-root.solid-mode .glass-chip,
  .np-root.solid-mode .np-lyric-pill,
  .np-root.solid-mode .glass-circle,
  .np-root.solid-mode .glass-pill-btn,
  .np-root.solid-mode .np-volume-row {
    background: var(--bg-glass-pill);
    border-color: var(--glass-border);
    box-shadow: none;
  }

  .np-root.solid-mode .glass-circle.active {
    background: var(--accent);
    color: var(--accent-contrast);
  }

  .np-root.solid-mode .glass-play-pill {
    border-radius: 999px;
    height: 52px;
    padding: 0 30px;
    box-shadow: none;
    transition: border-radius 0.22s var(--spring-expressive), transform 0.14s var(--spring-expressive);
  }

  .np-root.solid-mode .glass-play-pill.playing {
    border-radius: 18px;
  }

  .m3-seek-track {
    position: relative;
    width: 100%;
    height: 14px;
    margin: 15px 0;
    border-radius: 999px;
    background: var(--slider-track);
    cursor: pointer;
    overflow: visible;
  }

  .m3-seek-fill {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    border-radius: 999px;
    background: var(--slider-fill);
    pointer-events: none;
  }

  .m3-seek-thumb {
    position: absolute;
    top: 50%;
    width: 6px;
    height: 26px;
    border-radius: 999px;
    background: var(--text-primary);
    transform: translate(-50%, -50%);
    pointer-events: none;
    box-shadow: 0 2px 6px rgba(0, 0, 0, 0.28);
  }

  .np-vol-btn {
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .np-vol-btn:hover {
    color: var(--text-primary);
  }

  .np-vol-slider {
    flex: 1;
    accent-color: var(--slider-fill);
    cursor: pointer;
    height: 4px;
  }

  .np-vol-pct {
    min-width: 34px;
    text-align: right;
    font-size: 0.72rem;
    font-weight: 600;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  @media (max-width: 820px) {
    .np-glass-card {
      grid-template-columns: 1fr;
    }
    .np-art-frame {
      max-width: 240px;
    }
  }
</style>
