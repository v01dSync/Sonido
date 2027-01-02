<script lang="ts">
  import ProviderLogo from "./ProviderLogo.svelte";
  import { upgradeCoverUrl } from "../artwork";
  import type {
    PlaylistProvider,
    PlaylistSummary,
    SyncedLibraryPayload,
    TrackInfo,
  } from "../types";

  interface Props {
    mode: "create" | "add";
    track: TrackInfo | null;
    defaultProvider?: PlaylistProvider;
    localPlaylists: PlaylistSummary[];
    accountsLibrary: SyncedLibraryPayload;
    sonidoLogo: string;
    onClose: () => void;
    onCreatePlaylist: (params: {
      provider: PlaylistProvider;
      title: string;
      description: string;
      isPublic: boolean;
      initialTrack: TrackInfo | null;
    }) => Promise<void>;
    onAddTrack: (playlist: PlaylistSummary, track: TrackInfo) => Promise<void>;
    onOpenSettings: () => void;
  }

  let {
    mode,
    track,
    defaultProvider = "local",
    localPlaylists,
    accountsLibrary,
    sonidoLogo,
    onClose,
    onCreatePlaylist,
    onAddTrack,
    onOpenSettings,
  }: Props = $props();

  let activeMode = $state<"create" | "add">("create");
  let selectedProvider = $state<PlaylistProvider>("local");
  let title = $state("");
  let description = $state("");
  let isPublic = $state(false);
  let busy = $state(false);
  let busyPlaylistKey = $state<string | null>(null);
  let errorMsg = $state<string | null>(null);

  $effect(() => {
    activeMode = mode;
    selectedProvider = defaultProvider;
    errorMsg = null;
    if (mode === "create") {
      title = "";
      description = "";
      isPublic = false;
    }
  });

  const ytmConnected = $derived(accountsLibrary.accounts.youtubeMusic.connected);
  const spotifyConnected = $derived(accountsLibrary.accounts.spotify.connected);

  function isEditablePlaylist(p: PlaylistSummary): boolean {
    if (p.isLikedSongs) return false;
    const id = p.id.trim();
    if (
      id === "FEmusic_liked_videos" ||
      id === "VLLM" ||
      id === "LM" ||
      id === "__liked__"
    ) {
      return false;
    }
    if (/^liked\s+(songs|music)$/i.test(p.title.trim())) return false;
    return true;
  }

  const editableYtmPlaylists = $derived(
    accountsLibrary.playlists.filter((p) => p.provider === "ytm" && isEditablePlaylist(p)),
  );
  const editableSpotifyPlaylists = $derived(
    accountsLibrary.playlists.filter((p) => p.provider === "spotify" && isEditablePlaylist(p)),
  );

  const providerBlocked = $derived(
    (selectedProvider === "ytm" && !ytmConnected) ||
      (selectedProvider === "spotify" && !spotifyConnected),
  );

  async function submitCreate(e: Event) {
    e.preventDefault();
    if (!title.trim() || providerBlocked || busy) return;
    busy = true;
    errorMsg = null;
    try {
      await onCreatePlaylist({
        provider: selectedProvider,
        title: title.trim(),
        description: description.trim(),
        isPublic,
        initialTrack: track,
      });
      onClose();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      busy = false;
    }
  }

  async function handlePickPlaylist(pl: PlaylistSummary) {
    if (!track || busyPlaylistKey) return;
    busyPlaylistKey = `${pl.provider}:${pl.id}`;
    errorMsg = null;
    try {
      await onAddTrack(pl, track);
      onClose();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      busyPlaylistKey = null;
    }
  }

  function handleBackdropClick(e: MouseEvent) {
    if (e.target === e.currentTarget && !busy && !busyPlaylistKey) {
      onClose();
    }
  }
</script>

<div class="pl-modal-backdrop" role="presentation" onclick={handleBackdropClick}>
  <div class="pl-modal" role="dialog" aria-modal="true" aria-label={activeMode === "create" ? "Create Playlist" : "Add to Playlist"}>
    <div class="pl-modal-head">
      <div>
        <h2>{activeMode === "create" ? "Create Playlist" : "Add to Playlist"}</h2>
        <p>
          {#if activeMode === "create"}
            Choose where to save and sync your new playlist.
          {:else}
            Sync this song directly to a Local, YouTube Music, or Spotify playlist.
          {/if}
        </p>
      </div>
      <button type="button" class="pl-close-btn" aria-label="Close" onclick={onClose}>✕</button>
    </div>

    {#if track}
      <div class="pl-track-chip">
        <img
          src={upgradeCoverUrl(track.coverUrl) || sonidoLogo}
          alt={track.title}
          referrerpolicy="no-referrer"
        />
        <div class="pl-track-meta">
          <strong>{track.title}</strong>
          <span>{track.artist}</span>
        </div>
      </div>
    {/if}

    {#if activeMode === "create"}
      <form class="pl-form" onsubmit={submitCreate}>
        <div class="pl-field">
          <span class="pl-label">Save &amp; Sync Destination</span>
          <div class="pl-provider-grid">
            <button
              type="button"
              class="pl-provider-card"
              class:active={selectedProvider === "local"}
              onclick={() => { selectedProvider = "local"; errorMsg = null; }}
            >
              <ProviderLogo provider="local" size={18} />
              <strong>Local</strong>
              <span>Offline mix</span>
            </button>

            <button
              type="button"
              class="pl-provider-card"
              class:active={selectedProvider === "ytm"}
              onclick={() => { selectedProvider = "ytm"; errorMsg = null; }}
            >
              <ProviderLogo provider="ytm" size={18} />
              <strong>YouTube Music</strong>
              <span>{ytmConnected ? "Synced account" : "Not connected"}</span>
            </button>

            <button
              type="button"
              class="pl-provider-card"
              class:active={selectedProvider === "spotify"}
              onclick={() => { selectedProvider = "spotify"; errorMsg = null; }}
            >
              <ProviderLogo provider="spotify" size={18} />
              <strong>Spotify</strong>
              <span>{spotifyConnected ? "Synced account" : "Not connected"}</span>
            </button>
          </div>
        </div>

        {#if providerBlocked}
          <div class="pl-warn">
            <span>
              Connect {selectedProvider === "ytm" ? "YouTube Music" : "Spotify"} in Settings to create synced playlists on your account.
            </span>
            <button type="button" class="pl-link-btn" onclick={() => { onClose(); onOpenSettings(); }}>
              Open Settings
            </button>
          </div>
        {/if}

        <label class="pl-field">
          <span class="pl-label">Playlist Name</span>
          <input
            type="text"
            class="pl-input"
            placeholder="e.g. Late Night Drives"
            maxlength="100"
            bind:value={title}
            required
          />
        </label>

        <label class="pl-field">
          <span class="pl-label">Description (optional)</span>
          <input
            type="text"
            class="pl-input"
            placeholder="Add a short note about this playlist..."
            maxlength="200"
            bind:value={description}
          />
        </label>

        {#if selectedProvider !== "local"}
          <div class="pl-visibility-row">
            <span class="pl-label">Visibility</span>
            <div class="pl-vis-pills">
              <button
                type="button"
                class="pl-vis-pill"
                class:active={!isPublic}
                onclick={() => (isPublic = false)}
              >
                Private
              </button>
              <button
                type="button"
                class="pl-vis-pill"
                class:active={isPublic}
                onclick={() => (isPublic = true)}
              >
                Public
              </button>
            </div>
          </div>
        {/if}

        {#if errorMsg}
          <p class="pl-error">{errorMsg}</p>
        {/if}

        <div class="pl-actions">
          {#if track}
            <button
              type="button"
              class="pl-btn-ghost"
              disabled={busy}
              onclick={() => { activeMode = "add"; errorMsg = null; }}
            >
              ← Back
            </button>
          {/if}
          <button type="button" class="pl-btn-ghost" disabled={busy} onclick={onClose}>
            Cancel
          </button>
          <button
            type="submit"
            class="pl-btn-primary"
            disabled={busy || !title.trim() || providerBlocked}
          >
            {#if busy}
              Creating…
            {:else if selectedProvider === "ytm"}
              Create on YouTube Music
            {:else if selectedProvider === "spotify"}
              Create on Spotify
            {:else}
              Create Local Playlist
            {/if}
          </button>
        </div>
      </form>
    {:else}
      <div class="pl-picker-wrap">
        <button
          type="button"
          class="pl-new-inline"
          onclick={() => { activeMode = "create"; errorMsg = null; }}
        >
          + Create New Playlist (Local / YouTube Music / Spotify)
        </button>

        <div class="pl-picker-list">
          {#if localPlaylists.length > 0}
            <div class="pl-group-label">Local Playlists</div>
            {#each localPlaylists as pl (`local:${pl.id}`)}
              {@const key = `local:${pl.id}`}
              <button
                type="button"
                class="pl-pick-row"
                disabled={busyPlaylistKey !== null}
                onclick={() => void handlePickPlaylist(pl)}
              >
                <ProviderLogo provider="local" size={16} />
                <span class="pl-pick-title">{pl.title}</span>
                <span class="pl-pick-meta">{busyPlaylistKey === key ? "Adding…" : `${pl.trackCount} songs`}</span>
              </button>
            {/each}
          {/if}

          {#if editableYtmPlaylists.length > 0}
            <div class="pl-group-label">YouTube Music</div>
            {#each editableYtmPlaylists as pl (`ytm:${pl.id}`)}
              {@const key = `ytm:${pl.id}`}
              <button
                type="button"
                class="pl-pick-row"
                disabled={busyPlaylistKey !== null}
                onclick={() => void handlePickPlaylist(pl)}
              >
                <ProviderLogo provider="ytm" size={16} />
                <span class="pl-pick-title">{pl.title}</span>
                <span class="pl-pick-meta">{busyPlaylistKey === key ? "Syncing…" : "Sync to YTM"}</span>
              </button>
            {/each}
          {/if}

          {#if editableSpotifyPlaylists.length > 0}
            <div class="pl-group-label">Spotify</div>
            {#each editableSpotifyPlaylists as pl (`spotify:${pl.id}`)}
              {@const key = `spotify:${pl.id}`}
              <button
                type="button"
                class="pl-pick-row"
                disabled={busyPlaylistKey !== null}
                onclick={() => void handlePickPlaylist(pl)}
              >
                <ProviderLogo provider="spotify" size={16} />
                <span class="pl-pick-title">{pl.title}</span>
                <span class="pl-pick-meta">{busyPlaylistKey === key ? "Syncing…" : "Sync to Spotify"}</span>
              </button>
            {/each}
          {/if}

          {#if localPlaylists.length === 0 && editableYtmPlaylists.length === 0 && editableSpotifyPlaylists.length === 0}
            <div class="pl-empty">
              No editable playlists yet. Click above to create a Local, YouTube Music, or Spotify playlist.
            </div>
          {/if}
        </div>

        {#if errorMsg}
          <p class="pl-error">{errorMsg}</p>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .pl-modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 90;
    display: grid;
    place-items: center;
    padding: 20px;
    background: rgba(0, 0, 0, 0.56);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
  }

  :global(:root[data-win10="true"]) .pl-modal-backdrop {
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    background: rgba(0, 0, 0, 0.72);
  }

  .pl-modal {
    width: min(500px, 100%);
    max-height: min(82vh, 640px);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 22px;
    border-radius: 24px;
    background: var(--bg-popover, #18181d);
    border: 1px solid var(--glass-border-strong, rgba(255, 255, 255, 0.18));
    box-shadow: 0 28px 64px rgba(0, 0, 0, 0.48);
    color: var(--text-primary);
  }

  .pl-modal-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  .pl-modal-head h2 {
    margin: 0;
    font-size: 1.2rem;
    font-weight: 700;
  }

  .pl-modal-head p {
    margin: 4px 0 0;
    font-size: 0.8rem;
    color: var(--text-secondary);
  }

  .pl-close-btn {
    width: 30px;
    height: 30px;
    border-radius: 999px;
    border: 1px solid var(--glass-border);
    background: var(--bg-glass-pill);
    color: var(--text-primary);
    cursor: pointer;
    flex-shrink: 0;
  }

  .pl-track-chip {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 14px;
    background: var(--bg-card);
    border: 1px solid var(--glass-border);
  }

  .pl-track-chip img {
    width: 40px;
    height: 40px;
    border-radius: 9px;
    object-fit: cover;
    flex-shrink: 0;
  }

  .pl-track-meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .pl-track-meta strong,
  .pl-track-meta span {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pl-track-meta strong {
    font-size: 0.86rem;
  }

  .pl-track-meta span {
    font-size: 0.75rem;
    color: var(--text-secondary);
  }

  .pl-form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .pl-field {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .pl-label {
    font-size: 0.74rem;
    font-weight: 600;
    letter-spacing: 0.03em;
    color: var(--text-secondary);
    text-transform: uppercase;
  }

  .pl-provider-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }

  .pl-provider-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 11px 10px;
    border-radius: 14px;
    border: 1px solid var(--glass-border);
    background: var(--bg-card);
    color: var(--text-primary);
    text-align: left;
    cursor: pointer;
    transition: border-color 0.14s ease, background 0.14s ease;
  }

  .pl-provider-card:hover {
    background: var(--bg-card-hover);
  }

  .pl-provider-card.active {
    border-color: var(--accent);
    background: var(--bg-glass-strong);
  }

  .pl-provider-card strong {
    font-size: 0.82rem;
    margin-top: 2px;
  }

  .pl-provider-card span {
    font-size: 0.7rem;
    color: var(--text-secondary);
  }

  .pl-warn {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 12px;
    border-radius: 12px;
    border: 1px solid rgba(251, 191, 36, 0.35);
    background: rgba(251, 191, 36, 0.1);
    font-size: 0.76rem;
    color: var(--text-primary);
  }

  .pl-link-btn {
    border: none;
    background: transparent;
    color: var(--accent);
    font-size: 0.76rem;
    font-weight: 700;
    cursor: pointer;
    white-space: nowrap;
  }

  .pl-input {
    width: 100%;
    padding: 10px 12px;
    border-radius: 12px;
    border: 1px solid var(--glass-border);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 0.88rem;
    outline: none;
    box-sizing: border-box;
  }

  .pl-input:focus {
    border-color: var(--accent);
  }

  .pl-visibility-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .pl-vis-pills {
    display: flex;
    gap: 6px;
  }

  .pl-vis-pill {
    border: 1px solid var(--glass-border);
    background: var(--bg-glass-pill);
    color: var(--text-secondary);
    border-radius: 999px;
    padding: 5px 14px;
    font-size: 0.76rem;
    font-weight: 600;
    cursor: pointer;
  }

  .pl-vis-pill.active {
    background: var(--accent);
    color: var(--accent-contrast);
    border-color: transparent;
  }

  .pl-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }

  .pl-btn-ghost {
    height: 36px;
    padding: 0 14px;
    border-radius: 999px;
    border: 1px solid var(--glass-border);
    background: var(--bg-glass-pill);
    color: var(--text-primary);
    font-size: 0.8rem;
    font-weight: 500;
    cursor: pointer;
  }

  .pl-btn-primary {
    height: 36px;
    padding: 0 18px;
    border-radius: 999px;
    border: none;
    background: var(--accent);
    color: var(--accent-contrast);
    font-size: 0.8rem;
    font-weight: 700;
    cursor: pointer;
  }

  .pl-btn-primary:disabled,
  .pl-btn-ghost:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .pl-picker-wrap {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .pl-new-inline {
    width: 100%;
    padding: 10px 14px;
    border-radius: 14px;
    border: 1px dashed var(--glass-border-strong);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 0.82rem;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }

  .pl-new-inline:hover {
    background: var(--bg-card-hover);
    border-color: var(--accent);
  }

  .pl-picker-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
    max-height: 280px;
    overflow-y: auto;
  }

  .pl-group-label {
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-muted);
    margin: 8px 4px 2px;
  }

  .pl-pick-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    border-radius: 12px;
    border: 1px solid var(--glass-border);
    background: var(--bg-card);
    color: var(--text-primary);
    text-align: left;
    cursor: pointer;
  }

  .pl-pick-row:hover:not(:disabled) {
    background: var(--bg-card-hover);
    border-color: var(--glass-border-strong);
  }

  .pl-pick-title {
    flex: 1;
    min-width: 0;
    font-size: 0.84rem;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pl-pick-meta {
    font-size: 0.72rem;
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .pl-empty {
    padding: 20px 12px;
    text-align: center;
    font-size: 0.8rem;
    color: var(--text-secondary);
  }

  .pl-error {
    margin: 0;
    font-size: 0.78rem;
    color: #fca5a5;
  }
</style>
