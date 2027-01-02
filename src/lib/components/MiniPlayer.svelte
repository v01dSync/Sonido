<script lang="ts">
  import type { TrackInfo } from "../types";

  interface Props {
    currentTrack: TrackInfo | null;
    coverUrl: string;
    isPlaying: boolean;
    positionMs: number;
    durationMs: number;
    accentHex?: string;
    onTogglePlay: () => void;
    onPrev: () => void;
    onNext: () => void;
    onSeek: (posMs: number) => void;
    onExpand: () => void;
    onHideToTray: () => void;
  }

  let {
    currentTrack,
    coverUrl,
    isPlaying,
    positionMs,
    durationMs,
    accentHex,
    onTogglePlay,
    onPrev,
    onNext,
    onSeek,
    onExpand,
    onHideToTray,
  }: Props = $props();

  const progressPct = $derived(
    durationMs > 0 ? Math.min(100, Math.max(0, (positionMs / durationMs) * 100)) : 0,
  );

  function handleProgressClick(e: MouseEvent) {
    if (durationMs <= 0) return;
    const target = e.currentTarget as HTMLElement;
    const rect = target.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    onSeek(Math.round(ratio * durationMs));
  }
</script>

<div class="mini-shell" style={accentHex ? `--mini-accent: ${accentHex}` : undefined}>
  <div class="mini-top-row" data-tauri-drag-region>
    <img class="mini-art" src={coverUrl} alt={currentTrack?.title ?? "Sonido"} data-tauri-drag-region />

    <div class="mini-meta" data-tauri-drag-region>
      <strong data-tauri-drag-region>{currentTrack?.title ?? "Ready to play"}</strong>
      <span data-tauri-drag-region>{currentTrack?.artist ?? "Sonido Mini-Player"}</span>
    </div>

    <div class="mini-win-actions">
      <button
        type="button"
        class="mini-icon-btn"
        title="Expand to full window"
        aria-label="Expand to full window"
        onclick={onExpand}
      >
        <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2">
          <path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>
      <button
        type="button"
        class="mini-icon-btn"
        title="Hide to system tray"
        aria-label="Hide to system tray"
        onclick={onHideToTray}
      >
        <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2">
          <path d="M5 12h14" stroke-linecap="round" />
        </svg>
      </button>
    </div>
  </div>

  <div class="mini-controls">
    <button type="button" class="mini-ctrl-btn" title="Previous" aria-label="Previous track" onclick={onPrev}>
      <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor">
        <path d="M6 6h2v12H6zm3.5 6 8.5 6V6z" />
      </svg>
    </button>

    <button
      type="button"
      class="mini-play-btn"
      title={isPlaying ? "Pause" : "Play"}
      aria-label={isPlaying ? "Pause" : "Play"}
      onclick={onTogglePlay}
    >
      {#if isPlaying}
        <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor">
          <path d="M7 5h3.5v14H7zm6.5 0H17v14h-3.5z" />
        </svg>
      {:else}
        <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor">
          <path d="M8 5v14l11-7z" />
        </svg>
      {/if}
    </button>

    <button type="button" class="mini-ctrl-btn" title="Next" aria-label="Next track" onclick={onNext}>
      <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor">
        <path d="M16 6h2v12h-2zM6 18l8.5-6L6 6z" />
      </svg>
    </button>
  </div>

  <button
    type="button"
    class="mini-progress-track"
    aria-label="Seek track progress"
    onclick={handleProgressClick}
  >
    <span class="mini-progress-fill" style={`width: ${progressPct}%`}></span>
  </button>
</div>

<style>
  .mini-shell {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding: 10px 12px 12px;
    background: var(--bg-canvas, #121216);
    background-image: radial-gradient(
      140% 120% at 15% 0%,
      color-mix(in srgb, var(--mini-accent, #7c9cff) 24%, transparent),
      transparent 65%
    );
    color: var(--text-primary, #f5f5f7);
    border: 1px solid var(--glass-border, rgba(255, 255, 255, 0.14));
    user-select: none;
    overflow: hidden;
  }

  .mini-top-row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    cursor: grab;
  }

  .mini-top-row:active {
    cursor: grabbing;
  }

  .mini-art {
    width: 48px;
    height: 48px;
    border-radius: 11px;
    object-fit: cover;
    flex-shrink: 0;
    box-shadow: 0 6px 16px rgba(0, 0, 0, 0.35);
  }

  .mini-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .mini-meta strong,
  .mini-meta span {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .mini-meta strong {
    font-size: 0.9rem;
    font-weight: 700;
    line-height: 1.25;
  }

  .mini-meta span {
    font-size: 0.74rem;
    color: var(--text-secondary, rgba(245, 245, 247, 0.7));
  }

  .mini-win-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
    align-self: flex-start;
  }

  .mini-icon-btn {
    width: 26px;
    height: 26px;
    border-radius: 8px;
    border: 1px solid var(--glass-border, rgba(255, 255, 255, 0.12));
    background: var(--bg-glass-pill, rgba(255, 255, 255, 0.08));
    color: var(--text-primary, #f5f5f7);
    display: grid;
    place-items: center;
    cursor: pointer;
  }

  .mini-icon-btn:hover {
    background: var(--bg-card-hover, rgba(255, 255, 255, 0.18));
  }

  .mini-controls {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 14px;
    margin: 2px 0 6px;
  }

  .mini-ctrl-btn {
    width: 30px;
    height: 30px;
    border: none;
    border-radius: 999px;
    background: transparent;
    color: var(--text-primary, #f5f5f7);
    display: grid;
    place-items: center;
    cursor: pointer;
    opacity: 0.88;
  }

  .mini-ctrl-btn:hover {
    opacity: 1;
    background: var(--bg-glass-pill, rgba(255, 255, 255, 0.1));
  }

  .mini-play-btn {
    width: 34px;
    height: 34px;
    border: none;
    border-radius: 999px;
    background: var(--accent, #f5f5f7);
    color: var(--accent-contrast, #111);
    display: grid;
    place-items: center;
    cursor: pointer;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.3);
  }

  .mini-play-btn:hover {
    transform: scale(1.05);
  }

  .mini-progress-track {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 5px;
    padding: 0;
    border: none;
    background: rgba(255, 255, 255, 0.12);
    cursor: pointer;
    overflow: hidden;
  }

  .mini-progress-fill {
    display: block;
    height: 100%;
    background: var(--mini-accent, var(--accent, #f5f5f7));
    transition: width 0.12s linear;
  }
</style>
