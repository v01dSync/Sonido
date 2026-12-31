<script lang="ts">
  import { onMount } from "svelte";
  import { buildCodeIdeDocument, visibleCodeCharsAt, type CodeLang } from "../codeLyrics";
  import { findActiveLineIndex, wordSweepProgress } from "../lyricsSync";
  import type { ColorPalette, LyricLine, LyricWord, LyricsTrack, TrackInfo } from "../types";

  export type CinemaTheme = "constellation" | "editorial" | "messages" | "code";

  interface Props {
    theme: CinemaTheme;
    lyrics: LyricsTrack | null;
    track: TrackInfo | null;
    coverUrl: string;
    palette: ColorPalette;
    posMs: number;
    offsetMs: number;
    isPlaying: boolean;
    paused?: boolean;
    beat: number;
    bass: number;
    spectrum: number[];
    isFullscreen: boolean;
    showClock: boolean;
    oledDark: boolean;
    hasRomanized?: boolean;
    romanizeEnabled?: boolean;
    onThemeChange: (t: CinemaTheme) => void;
    onOffsetDelta: (delta: number) => void;
    onResetOffset: () => void;
    onToggleFullscreen: () => void;
    onToggleClock: () => void;
    onToggleOledDark: () => void;
    onToggleRomanize?: () => void;
    onExit: () => void;
  }

  let {
    theme,
    lyrics,
    track,
    coverUrl,
    palette,
    posMs,
    offsetMs,
    isPlaying,
    paused = false,
    beat,
    bass,
    spectrum: _spectrum = [],
    isFullscreen,
    showClock,
    oledDark,
    hasRomanized = false,
    romanizeEnabled = false,
    onThemeChange,
    onOffsetDelta,
    onResetOffset,
    onToggleFullscreen,
    onToggleClock,
    onToggleOledDark,
    onToggleRomanize,
    onExit,
  }: Props = $props();

  let settingsOpen = $state(false);
  let dockVisible = $state(true);
  let showSideAlbum = $state(true);
  let clockStr = $state("");
  let dateStr = $state("");

  let effPos = $derived(Math.max(0, posMs + 80 - offsetMs));
  let lines = $derived(lyrics?.lines ?? []);
  let activeLineIdx = $derived.by(() => {
    if (!lyrics || lyrics.syncMode === "plain" || lyrics.syncMode === "none") return -1;
    return findActiveLineIndex(lines, effPos);
  });

  // Update live clock display (matching video1 / video3 lockscreen aesthetic)
  function updateClock() {
    const now = new Date();
    clockStr = now.toLocaleTimeString([], { hour: "numeric", minute: "2-digit", hour12: false });
    dateStr = now.toLocaleDateString([], { weekday: "short", month: "short", day: "numeric" });
  }

  onMount(() => {
    updateClock();
    const timer = window.setInterval(updateClock, 15_000);
    return () => window.clearInterval(timer);
  });

  // ---------------------------------------------------------------------------
  // 1. CONSTELLATION ENGINE (video2 style: 2D star-node graph + spring camera)
  // ---------------------------------------------------------------------------
  interface StarNode {
    globalIdx: number;
    lineIdx: number;
    wordIdx: number;
    word: LyricWord;
    x: number;
    y: number;
    isLineBreak: boolean;
  }

  let starCanvas = $state<HTMLCanvasElement | null>(null);
  function seededUnit(seed: number): number {
    const raw = Math.sin(seed * 12.9898 + 78.233) * 43758.5453;
    return raw - Math.floor(raw);
  }

  let starNodes = $derived.by<StarNode[]>(() => {
    const out: StarNode[] = [];
    let curX = 0;
    let curY = 0;
    let g = 0;

    for (let li = 0; li < lines.length; li++) {
      const line = lines[li];
      const words =
        line.words.length > 0
          ? line.words
          : [{ text: line.text || "✦", startMs: line.startMs, endMs: line.endMs }];

      for (let wi = 0; wi < words.length; wi++) {
        if (g > 0) {
          // True 360-degree scattered constellation directions (like video2) with
          // collision avoidance against nearby stars so words never overlap.
          const baseAngle = seededUnit(g * 1.73 + li * 5.1) * Math.PI * 2;
          const baseRadius = (wi === 0 ? 235 : 175) + seededUnit(g * 3.17 + wi) * 115;

          let placedX = curX + Math.cos(baseAngle) * baseRadius;
          let placedY = curY + Math.sin(baseAngle) * baseRadius;
          const lookbackStart = Math.max(0, out.length - 14);

          for (let attempt = 0; attempt < 10; attempt++) {
            const ang = baseAngle + attempt * (Math.PI / 5);
            const rad = baseRadius + attempt * 18;
            const cx = curX + Math.cos(ang) * rad;
            const cy = curY + Math.sin(ang) * rad;
            let tooClose = false;
            for (let k = lookbackStart; k < out.length; k++) {
              const dx = cx - out[k].x;
              const dy = cy - out[k].y;
              if (dx * dx + dy * dy < 155 * 155) {
                tooClose = true;
                break;
              }
            }
            if (!tooClose) {
              placedX = cx;
              placedY = cy;
              break;
            }
          }
          curX = placedX;
          curY = placedY;
        }

        out.push({
          globalIdx: g,
          lineIdx: li,
          wordIdx: wi,
          word: words[wi],
          x: curX,
          y: curY,
          isLineBreak: wi === 0,
        });
        g += 1;
      }
    }
    return out;
  });

  function findActiveGlobalStar(nodes: StarNode[], tMs: number): number {
    if (nodes.length === 0) return -1;
    let lo = 0;
    let hi = nodes.length - 1;
    let ans = -1;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      if (nodes[mid].word.startMs <= tMs) {
        ans = mid;
        lo = mid + 1;
      } else {
        hi = mid - 1;
      }
    }
    return ans;
  }

  $effect(() => {
    if (paused || theme !== "constellation" || !starCanvas) return;
    const canvas = starCanvas;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let camX = starNodes[0]?.x ?? 0;
    let camY = starNodes[0]?.y ?? 0;
    let velX = 0;
    let velY = 0;
    let camScale = 1;
    let raf = 0;
    let lastT = performance.now();

    const drawLoop = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - lastT) * 0.001));
      lastT = now;

      const dpr = Math.min(2, window.devicePixelRatio || 1);
      const rect = canvas.getBoundingClientRect();
      const cw = Math.max(1, Math.floor(rect.width * dpr));
      const ch = Math.max(1, Math.floor(rect.height * dpr));
      if (canvas.width !== cw || canvas.height !== ch) {
        canvas.width = cw;
        canvas.height = ch;
      }

      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, cw, ch);

      const accent = palette.hexes[0] ?? "#ff4d4d";
      const accent2 = palette.hexes[1] ?? "#5ce1ff";

      if (starNodes.length === 0) {
        ctx.fillStyle = "rgba(255,255,255,0.45)";
        ctx.font = `600 ${Math.round(18 * dpr)}px "Segoe UI", Inter, sans-serif`;
        ctx.textAlign = "center";
        ctx.fillText(
          track ? `Waiting for synced words on ${track.title}...` : "Play a track to map constellation",
          cw * 0.5,
          ch * 0.5,
        );
        raf = requestAnimationFrame(drawLoop);
        return;
      }

      const activeIdx = Math.max(0, findActiveGlobalStar(starNodes, effPos));
      const targetNode = starNodes[activeIdx] ?? starNodes[0];

      // Critically-damped spring camera chasing the active spoken word
      const stiffness = 62;
      const damping = 14.5;
      const ax = (targetNode.x - camX) * stiffness - velX * damping;
      const ay = (targetNode.y - camY) * stiffness - velY * damping;
      velX += ax * dt;
      velY += ay * dt;
      camX += velX * dt;
      camY += velY * dt;

      const targetScale = (isPlaying ? 1.04 + beat * 0.06 : 0.94) * dpr;
      camScale += (targetScale - camScale) * 0.1;

      const winStart = Math.max(0, activeIdx - 14);
      const winEnd = Math.min(starNodes.length - 1, activeIdx + 16);

      ctx.save();
      ctx.translate(cw * 0.5, ch * 0.5);
      ctx.scale(camScale, camScale);
      ctx.translate(-camX, -camY);

      // Subtle background stardust near current viewport
      ctx.fillStyle = "rgba(255,255,255,0.16)";
      for (let i = 0; i < 24; i++) {
        const sx = camX + Math.sin(i * 19.7 + Math.floor(camX / 900) * 3.1) * 760;
        const sy = camY + Math.cos(i * 11.3 + Math.floor(camY / 600) * 2.7) * 440;
        ctx.beginPath();
        ctx.arc(sx, sy, 1.2 + (i % 3) * 0.45, 0, Math.PI * 2);
        ctx.fill();
      }

      // Secondary constellation web threads between spatially close neighbor stars
      for (let i = winStart; i <= winEnd; i++) {
        const a = starNodes[i];
        for (let j = i + 2; j <= Math.min(winEnd, i + 5); j++) {
          const b = starNodes[j];
          const dx = a.x - b.x;
          const dy = a.y - b.y;
          const d = Math.hypot(dx, dy);
          if (d < 340) {
            ctx.beginPath();
            ctx.moveTo(a.x, a.y - 16);
            ctx.lineTo(b.x, b.y - 16);
            ctx.lineWidth = 0.75;
            ctx.strokeStyle = "rgba(255,255,255,0.14)";
            ctx.globalAlpha = (1 - d / 340) * 0.35;
            ctx.stroke();
          }
        }
      }

      // Draw primary constellation tether lines between consecutive nodes
      for (let i = winStart; i < winEnd; i++) {
        const a = starNodes[i];
        const b = starNodes[i + 1];
        const dist = Math.abs(i - activeIdx);
        const passed = i < activeIdx;
        const sameLine = a.lineIdx === b.lineIdx;

        ctx.beginPath();
        ctx.moveTo(a.x, a.y - 16);
        ctx.lineTo(b.x, b.y - 16);
        ctx.lineWidth = passed && sameLine ? 1.5 : 1.0;
        if (i === activeIdx - 1 || i === activeIdx) {
          ctx.strokeStyle = accent;
          ctx.globalAlpha = 0.72;
        } else if (passed) {
          ctx.strokeStyle = "rgba(255,255,255,0.22)";
          ctx.globalAlpha = Math.max(0.08, 0.36 - dist * 0.025);
        } else {
          ctx.strokeStyle = sameLine ? "rgba(255,255,255,0.24)" : "rgba(255,255,255,0.1)";
          ctx.globalAlpha = Math.max(0.06, 0.34 - dist * 0.022);
        }
        ctx.stroke();
      }

      // Draw nodes + typography
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";

      for (let i = winStart; i <= winEnd; i++) {
        const node = starNodes[i];
        const isCurrent = i === activeIdx;
        const isPast = i < activeIdx;
        const dist = Math.abs(i - activeIdx);
        const alpha = isCurrent ? 1 : Math.max(0.14, 0.72 - dist * 0.06);

        const starY = node.y - 16;
        ctx.save();
        ctx.globalAlpha = alpha;

        // Star / reticle glyph above word
        const reticleR = isCurrent ? 9 + beat * 6 : 4;
        ctx.strokeStyle = isCurrent ? accent : isPast ? accent2 : "rgba(255,255,255,0.45)";
        ctx.lineWidth = isCurrent ? 2.2 : 1.1;

        if (isCurrent) {
          ctx.shadowColor = accent;
          ctx.shadowBlur = 18 + beat * 14;
        }

        // Crisp 4-point star crosshair
        ctx.beginPath();
        ctx.moveTo(node.x - reticleR, starY);
        ctx.lineTo(node.x + reticleR, starY);
        ctx.moveTo(node.x, starY - reticleR);
        ctx.lineTo(node.x, starY + reticleR);
        ctx.stroke();

        ctx.beginPath();
        ctx.arc(node.x, starY, isCurrent ? 3.2 : 1.8, 0, Math.PI * 2);
        ctx.fillStyle = isCurrent ? "#ffffff" : accent;
        ctx.fill();

        // Word label
        const fontSize = isCurrent ? 44 : isPast ? 17 : Math.max(15, 22 - dist * 0.8);
        const fontWeight = isCurrent ? 800 : 600;
        ctx.font = `${fontWeight} ${fontSize}px "Segoe UI", Inter, sans-serif`;

        if (isCurrent) {
          ctx.shadowColor = accent;
          ctx.shadowBlur = 16 + bass * 18;
          ctx.fillStyle = "#ffffff";
        } else {
          ctx.shadowBlur = 0;
          ctx.fillStyle = isPast ? "rgba(235,240,255,0.52)" : "rgba(226,232,255,0.62)";
        }

        ctx.fillText(node.word.text, node.x, node.y + (isCurrent ? 14 : 6));
        ctx.restore();
      }

      ctx.restore();
      raf = requestAnimationFrame(drawLoop);
    };

    raf = requestAnimationFrame(drawLoop);
    return () => cancelAnimationFrame(raf);
  });

  // ---------------------------------------------------------------------------
  // 2. EDITORIAL KINETIC ENGINE (video3 style: huge mixed typography + emojis)
  // ---------------------------------------------------------------------------
  function pickEmojiForWord(wordText: string, lineIdx: number, wordIdx: number): string | null {
    const clean = wordText.toLowerCase().replace(/[^a-z0-9']/g, "");
    const rules: [string[], string][] = [
      [["heart", "love", "lovin", "kiss", "romance"], "❤️‍🔥"],
      [["baby", "babe", "darling", "girl", "boy"], "💖"],
      [["pain", "hurt", "broke", "broken", "bleed", "cry", "sad"], "💔"],
      [["car", "porsche", "lamb", "drive", "speedin", "speed", "ride", "wagon"], "🏎️"],
      [["fire", "burn", "hot", "flame", "lit", "bright", "blinded", "lights"], "🔥"],
      [["rain", "storm", "wet", "drown", "tears", "ocean", "sea"], "🌧️"],
      [["snow", "snowman", "cold", "ice", "freeze", "freezing", "winter"], "❄️"],
      [["night", "dark", "moon", "midnight", "sleep", "dream"], "🌙"],
      [["star", "starboy", "sky", "fly", "high", "heaven", "angel"], "✨"],
      [["money", "cash", "rich", "lavish", "diamond", "gold", "ring"], "💎"],
      [["dance", "music", "song", "sing", "vibe", "party", "partying"], "🎶"],
      [["time", "clock", "wait", "waiting", "late", "forever"], "⏳"],
      [["look", "see", "eyes", "touch", "feel"], "👀"],
      [["fast", "quick", "run", "jump", "bandit", "flash"], "⚡"],
    ];
    for (const [keys, emoji] of rules) {
      if (keys.some((k) => clean === k || clean.includes(k))) {
        return emoji;
      }
    }
    // Add expressive floating emoji accents on periodic punch words so every song has life
    if (clean.length >= 4 && (lineIdx * 5 + wordIdx * 7) % 11 === 0) {
      const accents = ["✨", "💫", "🪩", "⚡", "🤍"];
      return accents[(lineIdx + wordIdx) % accents.length];
    }
    return null;
  }

  function editorialWordStyle(wordText: string, lineIdx: number, wordIdx: number): {
    variant: "sans" | "serif" | "pill" | "giant";
    badge: string | null;
  } {
    const clean = wordText.toLowerCase().replace(/[^a-z0-9]/g, "");
    const badge = pickEmojiForWord(wordText, lineIdx, wordIdx);

    const isNumOrShortPunch = /^\d+$/.test(clean) || (wordIdx === 0 && wordText.length <= 5);
    const seed = (lineIdx * 7 + wordIdx * 3) % 5;
    if (isNumOrShortPunch || seed === 2) return { variant: "pill", badge };
    if (seed === 1 || wordText.length >= 7) return { variant: "giant", badge };
    if (seed === 3) return { variant: "serif", badge };
    return { variant: "sans", badge };
  }

  let activeEditorialWords = $derived.by(() => {
    if (activeLineIdx < 0 || !lines[activeLineIdx]) return [];
    const line: LyricLine = lines[activeLineIdx];
    const words =
      line.words.length > 0
        ? line.words
        : [{ text: line.text, startMs: line.startMs, endMs: line.endMs }];
    // Progressive chunking: show up to 5 words per visual beat group so center stage stays giant & bold
    let activeW = 0;
    for (let i = 0; i < words.length; i++) {
      if (words[i].startMs <= effPos) activeW = i;
    }
    const chunkStart = Math.floor(activeW / 5) * 5;
    const slice = words.slice(chunkStart, chunkStart + 5);
    return slice.map((w, localIdx) => {
      const globalW = chunkStart + localIdx;
      const wp = wordSweepProgress(w, effPos);
      const started = effPos >= w.startMs - 40;
      return {
        key: `${activeLineIdx}-${globalW}`,
        word: w,
        wp,
        started,
        isCurrent: globalW === activeW,
        ...editorialWordStyle(w.text, activeLineIdx, globalW),
      };
    });
  });

  // ---------------------------------------------------------------------------
  // 3. MESSAGES ENGINE (Verci word-by-word iMessage + Apple Maps lyric cards)
  // ---------------------------------------------------------------------------
  interface ChatBubbleItem {
    idx: number;
    line: LyricLine;
    words: LyricWord[];
    visibleWords: LyricWord[];
    side: "left" | "right";
    hasTail: boolean;
    tightTop: boolean;
    isMapCard: boolean;
    mapVariant: "route" | "radar";
    timestampLabel: string | null;
  }

  let chatTrackEl = $state<HTMLDivElement | null>(null);
  let chatOffsetY = $state(0);
  let prevTrackHeight = 0;

  function resolveLineWords(line: LyricLine): LyricWord[] {
    if (line.words.length > 1) {
      return line.words;
    }
    const rawText = (line.words[0]?.text ?? line.text).trim();
    if (!rawText) return [];
    const tokens = rawText.split(/\s+/);
    if (tokens.length <= 1) {
      return [{ text: rawText, startMs: line.startMs, endMs: Math.max(line.startMs + 250, line.endMs) }];
    }
    const span = Math.max(tokens.length * 190, line.endMs - line.startMs);
    const step = span / tokens.length;
    return tokens.map((token, idx) => ({
      text: token,
      startMs: Math.round(line.startMs + idx * step),
      endMs: Math.round(line.startMs + (idx + 1) * step),
    }));
  }

  function formatMsgTimestamp(): string {
    const now = new Date();
    return now.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  }

  let visibleBubbles = $derived.by<ChatBubbleItem[]>(() => {
    if (activeLineIdx < 0) return [];
    const out: ChatBubbleItem[] = [];
    const maxIdx = Math.min(lines.length - 1, activeLineIdx);

    const sideFor = (i: number, text: string): "left" | "right" =>
      i % 4 === 2 || i % 4 === 3 || (text.length <= 20 && i % 5 === 1) ? "right" : "left";

    const isMapIndex = (i: number): boolean => {
      if (i === 0) return true;
      const l = lines[i];
      const prev = lines[i - 1];
      const gapBefore = prev ? Math.max(0, l.startMs - prev.endMs) : 0;
      return gapBefore > 4200 || (i >= 6 && i % 9 === 0);
    };

    let mapCount = 0;
    const baseTime = formatMsgTimestamp();

    for (let i = 0; i <= maxIdx; i++) {
      const l = lines[i];
      if (!l) continue;
      const words = resolveLineWords(l);
      const isLatest = i === activeLineIdx;
      const visibleWords = isLatest
        ? words.filter((w, wi) => effPos >= w.startMs - 20 || (wi === 0 && effPos >= l.startMs - 20))
        : words;

      if (isLatest && visibleWords.length === 0) {
        continue;
      }

      const mapCard = isMapIndex(i);
      const side: "left" | "right" = mapCard ? "left" : sideFor(i, l.text);
      const prevMap = i > 0 ? isMapIndex(i - 1) : false;
      const prevSide: "left" | "right" | null = i > 0 ? (prevMap ? "left" : sideFor(i - 1, lines[i - 1].text)) : null;

      const hasNextRendered = i < maxIdx;
      const nextMap = hasNextRendered ? isMapIndex(i + 1) : false;
      const nextSide: "left" | "right" | null = hasNextRendered
        ? (nextMap ? "left" : sideFor(i + 1, lines[i + 1].text))
        : null;

      const gapBefore = i > 0 ? Math.max(0, l.startMs - lines[i - 1].endMs) : 0;
      const timestampLabel = i === 0 || gapBefore > 8000 ? baseTime : null;

      const variant: "route" | "radar" = mapCount % 2 === 0 ? "route" : "radar";
      if (mapCard) mapCount += 1;

      out.push({
        idx: i,
        line: l,
        words,
        visibleWords,
        side,
        hasTail: !mapCard && (nextSide !== side || nextMap || i === maxIdx),
        tightTop: !mapCard && !prevMap && prevSide === side && gapBefore < 1800,
        isMapCard: mapCard,
        mapVariant: variant,
        timestampLabel,
      });
    }
    return out;
  });

  let latestBubbleWordCount = $derived(
    visibleBubbles.length > 0 ? visibleBubbles[visibleBubbles.length - 1].visibleWords.length : 0,
  );

  let showTypingBubble = $derived.by(() => {
    if (!isPlaying || lines.length === 0) return false;
    const nextIdx = activeLineIdx + 1;
    const nextLine = lines[nextIdx];
    if (!nextLine) return false;
    const gap = nextLine.startMs - effPos;
    return gap > 350 && gap < 1500;
  });

  // Measure height growth synchronously on bubble or wrapped-word insert and glide smoothly at 120fps
  $effect.pre(() => {
    visibleBubbles.length;
    latestBubbleWordCount;
    showTypingBubble;
    if (theme === "messages" && chatTrackEl) {
      prevTrackHeight = chatTrackEl.scrollHeight;
    }
  });

  $effect(() => {
    visibleBubbles.length;
    latestBubbleWordCount;
    showTypingBubble;
    if (theme === "messages" && chatTrackEl) {
      const nextH = chatTrackEl.scrollHeight;
      if (prevTrackHeight > 0 && nextH > prevTrackHeight) {
        chatOffsetY += nextH - prevTrackHeight;
      }
      prevTrackHeight = nextH;
    }
  });

  $effect(() => {
    if (paused || theme !== "messages") {
      if (theme !== "messages") {
        prevTrackHeight = 0;
        chatOffsetY = 0;
      }
      return;
    }
    let raf = 0;
    let lastT = performance.now();

    const tickScroll = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - lastT) * 0.001));
      lastT = now;
      if (Math.abs(chatOffsetY) > 0.08) {
        chatOffsetY *= Math.exp(-7.8 * dt);
      } else {
        chatOffsetY = 0;
      }
      raf = requestAnimationFrame(tickScroll);
    };

    raf = requestAnimationFrame(tickScroll);
    return () => cancelAnimationFrame(raf);
  });

  // ---------------------------------------------------------------------------
  // 4. CODE IDE ENGINE (3D perspective live-typed Python syntax lyrics + drop flip)
  // ---------------------------------------------------------------------------
  type CodeThemePref = "auto" | "light" | "dark";
  let codeThemePref = $state<CodeThemePref>("auto");
  let codeLang = $state<CodeLang>("python");
  let codeScrollY = $state(0);
  let codePanX = $state(0);
  const CODE_ROW_HEIGHT = 48;

  let codeDoc = $derived.by(() => buildCodeIdeDocument(track, lines, codeLang));

  let activeCodeLineIdx = $derived.by(() => {
    if (theme !== "code" || codeDoc.lines.length === 0) return 0;
    let best = 0;
    for (let i = 0; i < codeDoc.lines.length; i++) {
      if (codeDoc.lines[i].startMs <= effPos) {
        best = i;
      } else {
        break;
      }
    }
    return best;
  });

  let codeIsDark = $derived.by(() => {
    if (oledDark || codeThemePref === "dark") return true;
    if (codeThemePref === "light") return false;
    return codeDoc.darkFlipLineIdx > 0 && activeCodeLineIdx >= codeDoc.darkFlipLineIdx;
  });

  let codeViewportSlice = $derived.by(() => {
    const start = Math.max(0, activeCodeLineIdx - 7);
    const end = Math.min(codeDoc.lines.length - 1, activeCodeLineIdx);
    const out: { line: (typeof codeDoc.lines)[number]; idx: number }[] = [];
    for (let i = start; i <= end; i++) {
      out.push({ line: codeDoc.lines[i], idx: i });
    }
    return out;
  });

  $effect(() => {
    if (paused || theme !== "code") {
      if (theme !== "code") {
        codeScrollY = 0;
        codePanX = 0;
      }
      return;
    }
    let raf = 0;
    let lastT = performance.now();

    const tickCodeCam = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - lastT) * 0.001));
      lastT = now;
      const targetY = activeCodeLineIdx * CODE_ROW_HEIGHT;
      codeScrollY += (targetY - codeScrollY) * (1 - Math.exp(-10.5 * dt));
      if (Math.abs(targetY - codeScrollY) < 0.1) codeScrollY = targetY;

      const curLine = codeDoc.lines[activeCodeLineIdx];
      const typedChars = curLine ? visibleCodeCharsAt(curLine, effPos) + curLine.indent * 2 : 0;
      const targetX = typedChars > 32 ? Math.min(240, (typedChars - 32) * 8.5) : 0;
      codePanX += (targetX - codePanX) * (1 - Math.exp(-8.0 * dt));
      if (Math.abs(targetX - codePanX) < 0.1) codePanX = targetX;

      raf = requestAnimationFrame(tickCodeCam);
    };

    raf = requestAnimationFrame(tickCodeCam);
    return () => cancelAnimationFrame(raf);
  });

  function cycleCodeThemePref() {
    if (codeThemePref === "auto") codeThemePref = "light";
    else if (codeThemePref === "light") codeThemePref = "dark";
    else codeThemePref = "auto";
  }

  function cycleCodeLang() {
    if (codeLang === "python") codeLang = "typescript";
    else if (codeLang === "typescript") codeLang = "rust";
    else codeLang = "python";
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="cinema-root"
  class:oled-dark={oledDark}
  class:messages-mode={theme === "messages"}
  class:code-light={theme === "code" && !codeIsDark}
  class:code-dark={theme === "code" && codeIsDark}
  style={`--v-c1: ${palette.hexes[0] ?? "#f5f5f7"}; --v-c2: ${palette.hexes[1] ?? "#c7c7cc"}`}
  onmousemove={() => (dockVisible = true)}
>
  <!-- Atmospheric wallpaper/album backdrop (controlled by Album Blur / Pure OLED) -->
  {#if !oledDark}
    <div
      class="cinema-bg-art"
      style={`background-image: url("${coverUrl}"); opacity: ${(theme === "messages" ? 0.34 : 0.26) + bass * 0.14}`}
    ></div>
  {/if}
  <div class="cinema-vignette"></div>

  <!-- Optional lockscreen-style clock like video1 & video3 -->
  {#if showClock}
    <div class="cinema-clock">
      <div class="clock-date">{dateStr}</div>
      <div class="clock-time">{clockStr}</div>
    </div>
  {/if}

  <!-- THEME 1: CONSTELLATION -->
  {#if theme === "constellation"}
    <canvas bind:this={starCanvas} class="constellation-canvas"></canvas>

  <!-- THEME 2: EDITORIAL KINETIC TYPOGRAPHY -->
  {:else if theme === "editorial"}
    <div class="editorial-stage">
      {#if !lyrics || lyrics.lines.length === 0}
        <p class="cinema-empty">No synced lyrics loaded for this track yet.</p>
      {:else if lyrics.syncMode === "plain"}
        <p class="cinema-empty">Track has plain lyrics only — try Refresh for word-sync.</p>
      {:else if activeEditorialWords.length === 0}
        <div class="editorial-wait" style={`transform: scale(${1 + beat * 0.18})`}>✦</div>
      {:else}
        <div class="editorial-cluster">
          {#each activeEditorialWords as item (item.key)}
            <div
              class={`ed-word ed-${item.variant}`}
              class:appeared={item.started}
              class:current={item.isCurrent}
              style={`--ed-scale: ${item.isCurrent ? 1.06 + beat * 0.08 : 0.96}`}
            >
              {#if item.badge}
                <span class="ed-badge">{item.badge}</span>
              {/if}
              <span>{item.word.text}</span>
            </div>
          {/each}
        </div>
      {/if}
    </div>

  <!-- THEME 3: MESSAGES (Verci word-by-word iMessage + Apple Maps lyric cards) -->
  {:else if theme === "messages"}
    <div class="messages-stage">
      {#if showSideAlbum}
        <div
          class="floating-album-card"
          style={`transform: translate3d(0, ${(-beat * 8).toFixed(2)}px, 0) rotate(-4deg)`}
        >
          <img src={coverUrl} alt={track?.title ?? "Album cover"} referrerpolicy="no-referrer" />
          <div class="card-cap">
            <strong>{track?.title ?? "Sonido"}</strong>
            <span>{track?.artist ?? ""}</span>
          </div>
        </div>
      {/if}

      <div class="chat-viewport">
        <div
          class="chat-track"
          bind:this={chatTrackEl}
          style={`transform: translate3d(0, ${chatOffsetY.toFixed(2)}px, 0)`}
        >
          {#if visibleBubbles.length === 0}
            <div class="msg-timestamp"><strong>Today</strong> {formatMsgTimestamp()}</div>
            <div class="bubble-row left">
              <div class="msg-bubble left has-tail">
                <span class="msg-word settled">{track ? `Listening to ${track.title}…` : "Waiting for music…"}</span>
                <svg class="ios-tail left" viewBox="0 0 24 18" width="24" height="18" aria-hidden="true">
                  <path d="M24,18 L24,0 L6,0 L6,6 C6,11.5 3.6,15.4 0,17.4 C4.4,18.2 8.4,16.8 10.5,14.8 C12.8,17.0 17.5,18 24,18 Z" fill="#262629" />
                </svg>
              </div>
            </div>
          {:else}
            {#each visibleBubbles as item (item.idx)}
              {@const isLatest = item.idx === activeLineIdx}
              {#if item.timestampLabel}
                <div class="msg-timestamp"><strong>Today</strong> {item.timestampLabel}</div>
              {/if}

              {#if item.isMapCard}
                <div class="bubble-row left">
                  <div class="verci-map-card" class:older={!isLatest}>
                    <div class="map-visual" class:is-radar={item.mapVariant === "radar"}>
                      {#if item.mapVariant === "route"}
                        <svg class="map-svg" viewBox="0 0 360 120" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
                          <rect width="360" height="120" fill="#1b2338" />
                          <g fill="#232e4a" opacity="0.92">
                            <rect x="14" y="10" width="44" height="28" rx="4" />
                            <rect x="70" y="8" width="52" height="32" rx="4" />
                            <rect x="136" y="14" width="60" height="24" rx="4" />
                            <rect x="210" y="10" width="48" height="34" rx="4" />
                            <rect x="272" y="14" width="68" height="28" rx="4" />
                            <rect x="20" y="54" width="54" height="44" rx="4" />
                            <rect x="88" y="52" width="48" height="36" rx="4" />
                            <rect x="150" y="56" width="58" height="46" rx="4" />
                            <rect x="224" y="54" width="50" height="42" rx="4" />
                            <rect x="288" y="58" width="54" height="44" rx="4" />
                          </g>
                          <g stroke="#2d3b5c" stroke-width="2" fill="none" opacity="0.75">
                            <path d="M0 44 H360 M0 98 H360 M64 0 V120 M142 0 V120 M216 0 V120 M280 0 V120" />
                            <path d="M0 78 L360 32" stroke-width="1.5" opacity="0.45" />
                          </g>
                          <path
                            d="M 46 72 L 90 80 L 122 68 L 154 76 L 194 66 L 236 78 L 284 62"
                            fill="none"
                            stroke="#0a84ff"
                            stroke-width="10"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            opacity="0.28"
                          />
                          <path
                            d="M 46 72 L 90 80 L 122 68 L 154 76 L 194 66 L 236 78 L 284 62"
                            fill="none"
                            stroke="#1a8cff"
                            stroke-width="5.5"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                          />
                          <circle cx="240" cy="76" r="11" fill="rgba(10,132,255,0.28)" />
                          <circle cx="240" cy="76" r="7.5" fill="#ffffff" />
                          <circle cx="240" cy="76" r="4.5" fill="#0a84ff" />
                          <g transform="translate(284, 58)">
                            <ellipse cx="0" cy="4" rx="7" ry="3" fill="rgba(0,0,0,0.45)" />
                            <path d="M0,0 C-7,-9 -12,-14 -12,-21 A12,12 0 1,1 12,-21 C12,-14 7,-9 0,0 Z" fill="#ff453a" />
                            <circle cx="0" cy="-21" r="4.2" fill="#ffffff" />
                          </g>
                        </svg>
                      {:else}
                        <svg class="map-svg" viewBox="0 0 360 120" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
                          <rect width="360" height="120" fill="#111d42" />
                          <path d="M136 16 Q168 4 196 22 Q216 44 196 74 Q170 92 146 72 Q122 48 136 16 Z" fill="#1f4d3f" opacity="0.72" />
                          <path d="M150 28 Q170 20 184 34 Q194 52 178 68 Q162 76 150 60 Z" fill="#296652" opacity="0.78" />
                          <circle cx="174" cy="54" r="42" fill="none" stroke="rgba(255,255,255,0.16)" stroke-width="1.2" />
                          <circle cx="174" cy="54" r="30" fill="none" stroke="rgba(255,255,255,0.22)" stroke-width="1.2" />
                          <circle cx="174" cy="54" r="18" fill="rgba(10,132,255,0.18)" />
                          <path d="M174 54 L224 38 A52 52 0 0 1 224 70 Z" fill="rgba(10,132,255,0.26)" />
                          <circle cx="174" cy="54" r="9.5" fill="#ffffff" />
                          <circle cx="174" cy="54" r="6" fill="#0a84ff" />
                        </svg>
                      {/if}
                      <span class="apple-maps-badge">
                        <svg viewBox="0 0 14 17" width="10" height="12" fill="currentColor" aria-hidden="true">
                          <path d="M11.6 9.1c0-2 1.6-3 1.7-3.1-.9-1.4-2.4-1.6-2.9-1.6-1.2-.1-2.4.7-3 .7-.6 0-1.6-.7-2.6-.7-1.3 0-2.6.8-3.3 2-1.4 2.4-.4 6 1 8 .7 1 1.5 2 2.5 2 1 0 1.4-.7 2.6-.7s1.5.7 2.6.7c1.1 0 1.8-.9 2.4-1.9.8-1.1 1.1-2.2 1.1-2.3 0 0-2.1-.8-2.1-3.1zM9.6 3.1c.6-.7 1-1.7.9-2.6-.8 0-1.8.6-2.4 1.3-.5.6-1 1.6-.8 2.5.9.1 1.8-.5 2.3-1.2z" />
                        </svg>
                        <span>Maps</span>
                      </span>
                    </div>

                    <div class="map-card-body">
                      <div class="map-card-lyrics">
                        {#each item.visibleWords as w, wi (`${item.idx}-${wi}`)}
                          <span class="msg-word" class:settled={!isLatest}>{w.text}</span>
                        {/each}
                      </div>
                      <div class="map-card-footer">
                        <span class="map-nav-ico" aria-hidden="true">↱</span>
                        <span>{track?.album ? `${track.album} · ${track.artist}` : (track?.artist || "Now Playing")}</span>
                      </div>
                    </div>
                  </div>
                </div>
              {:else}
                <div class={`bubble-row ${item.side}`} class:tight-top={item.tightTop}>
                  <div
                    class={`msg-bubble ${item.side}`}
                    class:has-tail={item.hasTail}
                    class:tight-top={item.tightTop}
                    class:older={!isLatest}
                  >
                    {#each item.visibleWords as w, wi (`${item.idx}-${wi}`)}
                      <span class="msg-word" class:settled={!isLatest}>{w.text}</span>
                    {/each}

                    {#if item.hasTail}
                      {#if item.side === "left"}
                        <svg class="ios-tail left" viewBox="0 0 24 18" width="24" height="18" aria-hidden="true">
                          <path d="M24,18 L24,0 L6,0 L6,6 C6,11.5 3.6,15.4 0,17.4 C4.4,18.2 8.4,16.8 10.5,14.8 C12.8,17.0 17.5,18 24,18 Z" fill="#262629" />
                        </svg>
                      {:else}
                        <svg class="ios-tail right" viewBox="0 0 24 18" width="24" height="18" aria-hidden="true">
                          <path d="M0,18 L0,0 L18,0 L18,6 C18,11.5 20.4,15.4 24,17.4 C19.6,18.2 15.6,16.8 13.5,14.8 C11.2,17.0 6.5,18 0,18 Z" fill="#007aff" />
                        </svg>
                      {/if}
                    {/if}
                  </div>
                </div>
              {/if}
            {/each}

            {#if showTypingBubble}
              <div class="bubble-row left">
                <div class="msg-bubble left has-tail typing-bubble">
                  <span></span><span></span><span></span>
                  <svg class="ios-tail left" viewBox="0 0 24 18" width="24" height="18" aria-hidden="true">
                    <path d="M24,18 L24,0 L6,0 L6,6 C6,11.5 3.6,15.4 0,17.4 C4.4,18.2 8.4,16.8 10.5,14.8 C12.8,17.0 17.5,18 24,18 Z" fill="#262629" />
                  </svg>
                </div>
              </div>
            {/if}
          {/if}
        </div>
      </div>
    </div>

  <!-- THEME 4: CODE IDE (3D perspective Python live-typed lyrics + Light/Dark beat flip) -->
  {:else}
    <div class="code-stage" class:is-dark={codeIsDark}>
      {#if !lyrics || lyrics.lines.length === 0 || lyrics.syncMode === "plain"}
        <p class="cinema-empty code-empty">
          {!lyrics || lyrics.lines.length === 0
            ? "No synced lyrics loaded for this track yet."
            : "Code IDE needs time-synced lyrics — try Refresh or another provider."}
        </p>
      {:else}
        <div
          class="code-plane"
          style={`transform: perspective(1150px) rotateX(${(8.5 + bass * 1.4).toFixed(2)}deg) rotateY(-6.5deg) rotateZ(-2deg) scale(${(1 + beat * 0.014).toFixed(3)})`}
        >
          <div class="code-tab-anchor" style={`transform: translate3d(${(-codePanX).toFixed(2)}px, ${(-codeScrollY).toFixed(2)}px, 0)`}>
            <div class="ide-file-tab">
              <span>{codeDoc.fileName}</span>
            </div>

            {#each codeViewportSlice as entry (entry.idx)}
              {@const cl = entry.line}
              {@const dist = Math.abs(entry.idx - activeCodeLineIdx)}
              {@const isActive = entry.idx === activeCodeLineIdx}
              {@const shown = visibleCodeCharsAt(cl, effPos)}
              {@const complete = shown >= cl.totalChars}
              {@const blurPx = isActive ? 0 : Math.min(3.4, dist * 0.78)}
              {@const rowOpacity = isActive ? 1 : Math.max(0.16, 0.74 - (dist - 1) * 0.14)}
              <div
                class="ide-row"
                class:active={isActive}
                class:comment={cl.isComment}
                style={`top: ${entry.idx * CODE_ROW_HEIGHT}px; filter: blur(${blurPx.toFixed(2)}px); opacity: ${rowOpacity.toFixed(2)}`}
              >
                <span class="ide-lnum">{String(cl.lineNo).padStart(2, "0")}</span>
                <span class="ide-code" style={`padding-left: ${cl.indent * 1.35}rem`}>
                  {#each cl.tokens as tok, ti (ti)}
                    {@const visibleLen = Math.max(0, Math.min(tok.text.length, shown - tok.charStart))}
                    {#if visibleLen > 0}
                      <span class={`tok tok-${tok.kind}`} class:squig={tok.kind === "errorTarget" && complete}>
                        {tok.text.slice(0, visibleLen)}
                      </span>
                    {/if}
                  {/each}
                  {#if isActive}
                    <span class="ide-cursor" aria-hidden="true"></span>
                  {/if}
                  {#if cl.diagnostic && shown >= Math.max(1, Math.floor(cl.totalChars * 0.85))}
                    <span class="ide-diag">
                      <span class="diag-dot"></span>
                      {cl.diagnostic}
                    </span>
                  {/if}
                </span>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {/if}

  <!-- CINEMA MINIMAL FLOATING BOTTOM DOCK -->
  <div class="cinema-dock-wrap" class:hidden={!dockVisible && !settingsOpen}>
    {#if settingsOpen}
      <div class="cinema-popover">
        <div class="vp-row">
          <strong>Cinema Stage</strong>
          <button type="button" class="vp-chip" onclick={onExit}>Exit to Sonido</button>
        </div>
        <div class="vp-row">
          <span>Album Blur</span>
          <button type="button" class="vp-chip" class:active={!oledDark} onclick={onToggleOledDark}>
            {oledDark ? "OFF (OLED Black)" : "ON"}
          </button>
        </div>
        {#if theme === "messages"}
          <div class="vp-row">
            <span>Side Album Card</span>
            <button type="button" class="vp-chip" class:active={showSideAlbum} onclick={() => (showSideAlbum = !showSideAlbum)}>
              {showSideAlbum ? "ON" : "OFF"}
            </button>
          </div>
        {/if}
        <div class="vp-row">
          <span>Lockscreen Clock</span>
          <button type="button" class="vp-chip" onclick={onToggleClock}>
            {showClock ? "ON" : "OFF"}
          </button>
        </div>
        {#if hasRomanized && onToggleRomanize}
          <div class="vp-row">
            <span>Transliteration</span>
            <button type="button" class="vp-chip" onclick={onToggleRomanize}>
              {romanizeEnabled ? "Romanized" : "Original"}
            </button>
          </div>
        {/if}
        {#if theme === "code"}
          <div class="vp-row">
            <span>IDE Mode</span>
            <button type="button" class="vp-chip" onclick={cycleCodeThemePref}>
              {codeThemePref === "auto" ? "Auto Flip" : codeThemePref === "light" ? "Light IDE" : "Dark IDE"}
            </button>
          </div>
          <div class="vp-row">
            <span>Code Language</span>
            <button type="button" class="vp-chip" onclick={cycleCodeLang}>
              {codeLang === "python" ? "Python (.py)" : codeLang === "typescript" ? "TypeScript (.ts)" : "Rust (.rs)"}
            </button>
          </div>
        {/if}
        <div class="vp-row">
          <span>Sync Offset ({offsetMs >= 0 ? `+${offsetMs}` : offsetMs}ms)</span>
          <div class="vp-btns">
            <button type="button" class="vp-chip" onclick={() => onOffsetDelta(-250)}>-0.25s</button>
            <button type="button" class="vp-chip" onclick={onResetOffset}>0</button>
            <button type="button" class="vp-chip" onclick={() => onOffsetDelta(250)}>+0.25s</button>
          </div>
        </div>
      </div>
    {/if}

    <div class="cinema-dock">
      <div class="vd-track">
        <img src={coverUrl} alt="" class="vd-art" referrerpolicy="no-referrer" />
        <div class="vd-meta">
          <span class="vd-title">{track?.title ?? "Sonido"}</span>
          <span class="vd-artist">{track?.artist ?? ""}</span>
        </div>
      </div>

      <div class="vd-themes">
        <button
          type="button"
          class:active={theme === "constellation"}
          onclick={() => onThemeChange("constellation")}
        >
          Constellation
        </button>
        <button
          type="button"
          class:active={theme === "editorial"}
          onclick={() => onThemeChange("editorial")}
        >
          Editorial
        </button>
        <button
          type="button"
          class:active={theme === "messages"}
          onclick={() => onThemeChange("messages")}
        >
          Messages
        </button>
        <button
          type="button"
          class:active={theme === "code"}
          onclick={() => onThemeChange("code")}
        >
          Code IDE
        </button>
      </div>

      <div class="vd-actions">
        <button type="button" class="vd-icon" onclick={onToggleFullscreen} title="Toggle Fullscreen" aria-label="Toggle Fullscreen">
          {#if isFullscreen}
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M8 3v3a2 2 0 0 1-2 2H3M21 8h-3a2 2 0 0 1-2-2V3M3 16h3a2 2 0 0 1 2 2v3M16 21v-3a2 2 0 0 1 2-2h3" />
            </svg>
          {:else}
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7" />
            </svg>
          {/if}
        </button>
        <button
          type="button"
          class="vd-icon"
          class:active={settingsOpen}
          onclick={() => (settingsOpen = !settingsOpen)}
          title="Stage Settings"
          aria-label="Stage Settings"
        >
          <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="12" cy="12" r="3" />
            <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
          </svg>
        </button>
        <button type="button" class="vd-hide" onclick={onExit} title="Back to Sonido Player">
          Exit
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .cinema-root {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #06060b;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    border-radius: 14px;
    transition: background 0.45s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .cinema-root.oled-dark {
    background: #000000;
  }

  .cinema-root.code-light {
    background: radial-gradient(circle at 50% 45%, #ffffff 0%, #eef2f7 68%, #dde5f0 100%);
  }

  .cinema-root.code-light .cinema-bg-art {
    opacity: 0.06 !important;
  }

  .cinema-root.code-light .cinema-vignette {
    background: radial-gradient(circle at center, transparent 48%, rgba(148, 163, 184, 0.24) 100%);
  }

  .cinema-root.code-light .clock-date {
    color: rgba(15, 23, 42, 0.52);
  }

  .cinema-root.code-light .clock-time {
    color: rgba(15, 23, 42, 0.78);
  }

  .cinema-root.code-dark {
    background: radial-gradient(circle at 46% 48%, #0a1426 0%, #050811 58%, #020308 100%);
  }

  .cinema-root.code-dark .cinema-bg-art {
    opacity: 0.14 !important;
  }

  .cinema-root.code-dark .cinema-vignette {
    background: radial-gradient(circle at center, rgba(14, 165, 233, 0.06) 0%, rgba(2, 4, 10, 0.86) 80%);
  }

  .cinema-bg-art {
    position: absolute;
    inset: -12%;
    background-size: cover;
    background-position: center;
    filter: blur(58px) saturate(145%);
    transition: opacity 0.25s ease;
    pointer-events: none;
  }

  .cinema-vignette {
    position: absolute;
    inset: 0;
    background: radial-gradient(circle at center, rgba(6, 6, 12, 0.35), rgba(4, 4, 8, 0.88));
    pointer-events: none;
  }

  .oled-dark .cinema-vignette {
    display: none;
  }

  .cinema-clock {
    position: absolute;
    top: 28px;
    left: 50%;
    transform: translateX(-50%);
    text-align: center;
    z-index: 4;
    pointer-events: none;
  }

  .clock-date {
    font-size: 0.82rem;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.65);
    letter-spacing: 0.04em;
  }

  .clock-time {
    font-size: 3.1rem;
    font-weight: 700;
    line-height: 1;
    color: rgba(255, 255, 255, 0.86);
    letter-spacing: -0.03em;
  }

  .cinema-empty {
    position: relative;
    z-index: 3;
    color: rgba(255, 255, 255, 0.55);
    font-size: 1rem;
  }

  /* ---- THEME 1: CONSTELLATION ---- */
  .constellation-canvas {
    position: relative;
    z-index: 3;
    width: 100%;
    height: 100%;
    display: block;
  }

  /* ---- THEME 2: EDITORIAL ---- */
  .editorial-stage {
    position: relative;
    z-index: 3;
    width: min(860px, 90%);
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 40px 24px 90px;
  }

  .editorial-wait {
    font-size: 2.2rem;
    color: var(--v-c1);
    text-shadow: 0 0 24px var(--v-c1);
    transition: transform 0.1s ease-out;
  }

  .editorial-cluster {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: center;
    gap: 14px 20px;
    text-align: center;
  }

  .ed-word {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: #ffffff;
    opacity: 0;
    transform: translateY(18px) scale(0.75);
    transition:
      opacity 0.22s cubic-bezier(0.22, 1, 0.36, 1),
      transform 0.28s cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  .ed-word.appeared {
    opacity: 0.72;
    transform: translateY(0) scale(var(--ed-scale, 1));
  }

  .ed-word.current {
    opacity: 1;
    text-shadow:
      0 0 28px var(--v-c1),
      0 6px 26px rgba(0, 0, 0, 0.6);
  }

  .ed-sans {
    font-size: clamp(2.1rem, 4.4vw, 3.8rem);
    font-weight: 800;
    letter-spacing: -0.04em;
  }

  .ed-giant {
    font-size: clamp(2.7rem, 5.8vw, 4.9rem);
    font-weight: 900;
    letter-spacing: -0.045em;
    line-height: 0.98;
  }

  .ed-serif {
    font-family: Georgia, "Times New Roman", serif;
    font-style: italic;
    font-size: clamp(2.3rem, 4.8vw, 4.1rem);
    font-weight: 700;
    color: #fff5ea;
  }

  .ed-pill {
    font-size: clamp(1.9rem, 4vw, 3.3rem);
    font-weight: 800;
    padding: 4px 20px 6px;
    border-radius: 18px;
    background: linear-gradient(135deg, rgba(255, 255, 255, 0.16), rgba(255, 255, 255, 0.06));
    border: 1px solid rgba(255, 255, 255, 0.26);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.4);
  }

  .ed-word.current.ed-pill {
    background: rgba(255, 255, 255, 0.94);
    color: #090a0d;
    text-shadow: none;
  }

  .ed-badge {
    font-size: 0.68em;
    line-height: 1;
    display: inline-block;
    transform: rotate(-7deg) translateY(-2px);
    filter: drop-shadow(0 4px 12px rgba(0, 0, 0, 0.45));
    animation: emojiPop 0.34s cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  @keyframes emojiPop {
    from {
      opacity: 0;
      transform: scale(0.4) rotate(-20deg);
    }
    to {
      opacity: 1;
      transform: scale(1) rotate(-7deg) translateY(-2px);
    }
  }

  /* ---- THEME 3: MESSAGES (Verci Apple Messages + Maps Lyric Cards) ---- */
  .cinema-root.messages-mode.oled-dark {
    background: #000000;
  }

  .cinema-root.messages-mode:not(.oled-dark) .cinema-vignette {
    background: radial-gradient(circle at center, rgba(6, 7, 12, 0.36), rgba(3, 4, 8, 0.82));
  }

  .messages-stage {
    position: relative;
    z-index: 3;
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 58px 20px 88px;
  }

  .floating-album-card {
    position: absolute;
    left: max(28px, 5%);
    top: 22%;
    width: 176px;
    padding: 11px 11px 14px;
    border-radius: 20px;
    background: rgba(24, 26, 32, 0.56);
    backdrop-filter: blur(26px) saturate(160%);
    -webkit-backdrop-filter: blur(26px) saturate(160%);
    border: 1px solid rgba(255, 255, 255, 0.16);
    box-shadow: 0 24px 54px rgba(0, 0, 0, 0.58), inset 0 1px 0 rgba(255, 255, 255, 0.14);
    transition: transform 0.22s cubic-bezier(0.22, 1, 0.36, 1);
    pointer-events: none;
    will-change: transform;
  }

  .floating-album-card img {
    width: 100%;
    aspect-ratio: 1;
    border-radius: 13px;
    object-fit: cover;
    margin-bottom: 9px;
    border: 1px solid rgba(255, 255, 255, 0.12);
  }

  .card-cap strong,
  .card-cap span {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .card-cap strong {
    font-size: 0.84rem;
    font-weight: 700;
    color: #ffffff;
  }

  .card-cap span {
    font-size: 0.72rem;
    color: rgba(255, 255, 255, 0.68);
  }

  @media (max-width: 1040px) {
    .floating-album-card {
      display: none;
    }
  }

  .chat-viewport {
    position: relative;
    width: min(560px, 94%);
    height: min(560px, 100%);
    overflow: hidden;
    mask-image: linear-gradient(to bottom, transparent 0%, rgba(0, 0, 0, 0.55) 14%, black 30%, black 100%);
    -webkit-mask-image: linear-gradient(to bottom, transparent 0%, rgba(0, 0, 0, 0.55) 14%, black 30%, black 100%);
  }

  .chat-track {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    flex-direction: column;
    padding: 12px 14px 12px;
    will-change: transform;
  }

  .msg-timestamp {
    align-self: center;
    margin: 14px 0 6px;
    font-size: 0.74rem;
    font-weight: 500;
    color: #98989f;
    letter-spacing: -0.01em;
  }

  .msg-timestamp strong {
    font-weight: 700;
    color: #aeaeb2;
  }

  .bubble-row {
    display: flex;
    flex-direction: column;
    gap: 5px;
    width: 100%;
    margin-top: 13px;
  }

  .bubble-row.tight-top {
    margin-top: 4px;
  }

  .bubble-row.left {
    align-items: flex-start;
  }

  .bubble-row.right {
    align-items: flex-end;
  }

  .msg-bubble {
    position: relative;
    max-width: 82%;
    padding: 11px 18px;
    border-radius: 24px;
    font-family: "SF Pro Rounded", "SF Pro Display", "Nunito", "Inter", -apple-system, BlinkMacSystemFont, system-ui, sans-serif;
    font-size: 1.22rem;
    font-weight: 700;
    line-height: 1.26;
    letter-spacing: -0.018em;
    -webkit-font-smoothing: antialiased;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 0.28em;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.34);
    animation: verciBubbleIn 0.36s cubic-bezier(0.16, 1, 0.3, 1) both;
    transition: opacity 0.3s ease;
    will-change: transform, opacity;
  }

  @keyframes verciBubbleIn {
    from {
      opacity: 0;
      transform: translate3d(0, 16px, 0) scale(0.94);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  @keyframes verciWordPop {
    from {
      opacity: 0;
      transform: translate3d(0, 5px, 0) scale(1.11);
      filter: blur(2.5px);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
      filter: blur(0);
    }
  }

  .msg-bubble.left {
    align-self: flex-start;
    background: rgba(38, 38, 42, 0.88);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    color: #ffffff;
  }

  .msg-bubble.right {
    align-self: flex-end;
    background: linear-gradient(180deg, #168aff 0%, #007aff 100%);
    color: #ffffff;
  }

  .oled-dark .msg-bubble.left {
    background: #262629;
    backdrop-filter: none;
  }

  .msg-bubble.left.tight-top:not(.has-tail) {
    border-top-left-radius: 17px;
    border-bottom-left-radius: 17px;
  }

  .msg-bubble.right.tight-top:not(.has-tail) {
    border-top-right-radius: 17px;
    border-bottom-right-radius: 17px;
  }

  .ios-tail {
    position: absolute;
    bottom: 0;
    pointer-events: none;
    z-index: 0;
  }

  .ios-tail.left {
    left: -6px;
  }

  .ios-tail.right {
    right: -6px;
  }

  .msg-bubble.older {
    opacity: 0.96;
  }

  .msg-word {
    position: relative;
    z-index: 1;
    display: inline-block;
    color: #ffffff;
    transform-origin: center bottom;
    animation: verciWordPop 0.28s cubic-bezier(0.16, 1, 0.3, 1) both;
    will-change: transform, opacity, filter;
  }

  .msg-word.settled {
    animation: none;
    opacity: 1;
    will-change: auto;
  }

  /* Apple Maps Rich Lyric Card */
  .verci-map-card {
    width: min(384px, 88%);
    border-radius: 24px;
    overflow: hidden;
    background: rgba(28, 28, 32, 0.92);
    backdrop-filter: blur(22px);
    -webkit-backdrop-filter: blur(22px);
    border: 1px solid rgba(255, 255, 255, 0.08);
    box-shadow: 0 18px 42px rgba(0, 0, 0, 0.56);
    animation: verciBubbleIn 0.38s cubic-bezier(0.16, 1, 0.3, 1) both;
    transition: opacity 0.3s ease;
  }

  .oled-dark .verci-map-card {
    background: #1c1c1e;
    backdrop-filter: none;
  }

  .verci-map-card.older {
    opacity: 0.95;
  }

  .map-visual {
    position: relative;
    width: 100%;
    height: 122px;
    overflow: hidden;
    background: #141c30;
  }

  .map-svg {
    width: 100%;
    height: 100%;
    display: block;
  }

  .apple-maps-badge {
    position: absolute;
    left: 12px;
    bottom: 9px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-family: "SF Pro Rounded", "SF Pro Display", "Nunito", "Inter", -apple-system, BlinkMacSystemFont, sans-serif;
    font-size: 0.78rem;
    font-weight: 700;
    color: rgba(255, 255, 255, 0.9);
    text-shadow: 0 1px 4px rgba(0, 0, 0, 0.7);
    pointer-events: none;
  }

  .map-card-body {
    padding: 13px 18px 15px;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .map-card-lyrics {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 0.28em;
    font-family: "SF Pro Rounded", "SF Pro Display", "Nunito", "Inter", -apple-system, BlinkMacSystemFont, system-ui, sans-serif;
    font-size: 1.24rem;
    font-weight: 800;
    line-height: 1.22;
    letter-spacing: -0.02em;
    color: #ffffff;
  }

  .map-card-footer {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 0.76rem;
    font-weight: 500;
    color: #8e8e93;
  }

  .map-nav-ico {
    display: inline-grid;
    place-items: center;
    width: 16px;
    height: 16px;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.14);
    color: #c7c7cc;
    font-size: 0.64rem;
    line-height: 1;
    flex-shrink: 0;
  }

  .map-card-footer span:last-child {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .typing-bubble {
    gap: 5px;
    padding: 13px 17px;
  }

  .typing-bubble span {
    position: relative;
    z-index: 1;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.55);
    animation: bounceDot 1s infinite ease-in-out;
  }

  .typing-bubble span:nth-child(2) {
    animation-delay: 0.16s;
  }

  .typing-bubble span:nth-child(3) {
    animation-delay: 0.32s;
  }

  @keyframes bounceDot {
    0%, 80%, 100% {
      transform: translateY(0);
      opacity: 0.45;
    }
    40% {
      transform: translateY(-4px);
      opacity: 1;
    }
  }

  /* ---- MINIMAL CINEMA BOTTOM DOCK ---- */
  .cinema-dock-wrap {
    position: absolute;
    bottom: 20px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 40;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    transition: opacity 0.25s ease;
  }

  .cinema-dock-wrap.hidden {
    opacity: 0.34;
  }

  .cinema-dock-wrap:hover,
  .cinema-dock-wrap:focus-within {
    opacity: 1;
  }

  .cinema-popover {
    width: 332px;
    padding: 16px;
    border-radius: 22px;
    background: rgba(18, 20, 26, 0.88);
    backdrop-filter: blur(42px) saturate(180%);
    -webkit-backdrop-filter: blur(42px) saturate(180%);
    border: 1px solid rgba(255, 255, 255, 0.22);
    box-shadow: 0 28px 64px rgba(0, 0, 0, 0.72), inset 0 1px 0 rgba(255, 255, 255, 0.18);
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-size: 0.8rem;
    color: rgba(255, 255, 255, 0.9);
  }

  .vp-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .vp-btns {
    display: flex;
    gap: 5px;
  }

  .vp-chip {
    padding: 5px 11px;
    border-radius: 999px;
    font-size: 0.73rem;
    font-weight: 500;
    background: rgba(255, 255, 255, 0.10);
    border: 1px solid rgba(255, 255, 255, 0.16);
    color: #ffffff;
    cursor: pointer;
    transition: background 0.15s ease, border-color 0.15s ease;
  }

  .vp-chip:hover {
    background: rgba(255, 255, 255, 0.22);
    border-color: rgba(255, 255, 255, 0.30);
  }

  .vp-chip.active {
    background: rgba(255, 255, 255, 0.94);
    border-color: transparent;
    color: #090a0d;
    font-weight: 600;
  }

  .cinema-dock {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 10px;
    border-radius: 999px;
    background: rgba(18, 20, 26, 0.68);
    backdrop-filter: blur(40px) saturate(175%);
    -webkit-backdrop-filter: blur(40px) saturate(175%);
    border: 1px solid rgba(255, 255, 255, 0.22);
    box-shadow: 0 22px 52px rgba(0, 0, 0, 0.64), inset 0 1px 0 rgba(255, 255, 255, 0.20);
  }

  :global(:root[data-win10="true"]) .cinema-popover,
  :global(:root[data-win10="true"]) .cinema-dock {
    backdrop-filter: blur(14px) saturate(140%);
    -webkit-backdrop-filter: blur(14px) saturate(140%);
  }

  .vd-track {
    display: flex;
    align-items: center;
    gap: 9px;
    max-width: 185px;
    padding-left: 2px;
  }

  .vd-art {
    width: 32px;
    height: 32px;
    border-radius: 10px;
    object-fit: cover;
    border: 1px solid rgba(255, 255, 255, 0.16);
    flex-shrink: 0;
  }

  .vd-meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .vd-title,
  .vd-artist {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .vd-title {
    font-size: 0.78rem;
    font-weight: 600;
    color: #ffffff;
  }

  .vd-artist {
    font-size: 0.67rem;
    color: rgba(255, 255, 255, 0.62);
  }

  .vd-themes {
    display: flex;
    align-items: center;
    gap: 3px;
    padding: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    border: 1px solid rgba(255, 255, 255, 0.12);
  }

  .vd-themes button {
    border: none;
    background: transparent;
    padding: 6px 13px;
    border-radius: 999px;
    font-size: 0.75rem;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.74);
    cursor: pointer;
    transition: background 0.16s ease, color 0.16s ease;
  }

  .vd-themes button:hover {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.10);
  }

  .vd-themes button.active {
    background: rgba(255, 255, 255, 0.94);
    color: #090a0d;
    font-weight: 600;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.28);
  }

  .vd-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-left: 8px;
    border-left: 1px solid rgba(255, 255, 255, 0.14);
  }

  .vd-icon {
    width: 32px;
    height: 32px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.92);
    display: grid;
    place-items: center;
    padding: 0;
    cursor: pointer;
    transition: background 0.15s ease, border-color 0.15s ease;
  }

  .vd-icon:hover,
  .vd-icon.active {
    background: rgba(255, 255, 255, 0.20);
    border-color: rgba(255, 255, 255, 0.28);
    color: #ffffff;
  }

  .vd-hide {
    height: 32px;
    padding: 0 13px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: rgba(255, 255, 255, 0.11);
    color: #ffffff;
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
    transition: background 0.15s ease, border-color 0.15s ease;
  }

  .vd-hide:hover {
    background: rgba(255, 255, 255, 0.22);
    border-color: rgba(255, 255, 255, 0.30);
  }

  /* ---- THEME 4: CODE IDE (Python Kinetic Lyrics) ---- */
  .code-stage {
    position: relative;
    z-index: 3;
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    padding: 40px 24px 96px;
    font-family: "JetBrains Mono", "Cascadia Code", "Fira Code", Consolas, ui-monospace, monospace;
    --ide-ink: #1e293b;
    --ide-lnum: rgba(100, 116, 139, 0.55);
    --ide-kw: #2563eb;
    --ide-fn: #0284c7;
    --ide-var: #334155;
    --ide-type: #059669;
    --ide-str: #ea580c;
    --ide-punct: #475569;
    --ide-comment: #64748b;
    --ide-band: rgba(14, 165, 233, 0.10);
    --ide-band-border: rgba(14, 165, 233, 0.22);
    --ide-cursor: #0ea5e9;
    --ide-tab-bg: rgba(255, 255, 255, 0.86);
    --ide-tab-border: rgba(15, 23, 42, 0.08);
    --ide-tab-ink: #475569;
    --ide-glow: none;
  }

  .code-stage.is-dark {
    --ide-ink: #e2e8f0;
    --ide-lnum: rgba(148, 163, 184, 0.42);
    --ide-kw: #60a5fa;
    --ide-fn: #38bdf8;
    --ide-var: #cbd5e1;
    --ide-type: #34d399;
    --ide-str: #fb923c;
    --ide-punct: #94a3b8;
    --ide-comment: #64748b;
    --ide-band: rgba(56, 189, 248, 0.12);
    --ide-band-border: rgba(56, 189, 248, 0.26);
    --ide-cursor: #38bdf8;
    --ide-tab-bg: rgba(15, 23, 42, 0.72);
    --ide-tab-border: rgba(148, 163, 184, 0.18);
    --ide-tab-ink: #94a3b8;
    --ide-glow: 0 0 18px rgba(56, 189, 248, 0.32);
  }

  .code-stage:not(.is-dark) .code-empty {
    color: rgba(15, 23, 42, 0.56);
  }

  .code-plane {
    position: relative;
    width: min(860px, 92vw);
    height: 360px;
    transform-style: preserve-3d;
    transition: transform 0.18s ease-out;
  }

  .code-tab-anchor {
    position: relative;
    width: 100%;
    top: 50%;
    margin-top: -24px;
    will-change: transform;
  }

  .ide-file-tab {
    position: absolute;
    top: -42px;
    left: 46px;
    display: inline-flex;
    align-items: center;
    padding: 5px 13px;
    border-radius: 8px;
    background: var(--ide-tab-bg);
    border: 1px solid var(--ide-tab-border);
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.10);
    font-size: 0.72rem;
    font-weight: 500;
    color: var(--ide-tab-ink);
    letter-spacing: 0.01em;
    transition: background 0.45s ease, color 0.45s ease, border-color 0.45s ease;
  }

  .ide-row {
    position: absolute;
    left: 0;
    right: -140px;
    height: 48px;
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 0 18px;
    border-radius: 9px;
    font-size: clamp(1.02rem, 2.05vw, 1.38rem);
    font-weight: 500;
    line-height: 1.3;
    white-space: nowrap;
    transition: filter 0.32s ease, opacity 0.32s ease, background 0.35s ease;
  }

  .ide-row.active {
    background: var(--ide-band);
    box-shadow: inset 0 0 0 1px var(--ide-band-border);
    text-shadow: var(--ide-glow);
  }

  .ide-lnum {
    width: 24px;
    text-align: right;
    font-size: 0.78rem;
    font-weight: 500;
    color: var(--ide-lnum);
    user-select: none;
    flex-shrink: 0;
  }

  .ide-code {
    display: inline-flex;
    align-items: center;
    white-space: pre;
    color: var(--ide-ink);
  }

  .tok {
    white-space: pre;
  }

  .tok-kw {
    color: var(--ide-kw);
    font-weight: 600;
  }

  .tok-fn {
    color: var(--ide-fn);
  }

  .tok-var {
    color: var(--ide-var);
  }

  .tok-type {
    color: var(--ide-type);
    font-weight: 600;
  }

  .tok-str {
    color: var(--ide-str);
  }

  .tok-punct {
    color: var(--ide-punct);
  }

  .tok-comment {
    color: var(--ide-comment);
    font-style: italic;
  }

  .tok-errorTarget {
    color: var(--ide-fn);
  }

  .tok.squig {
    text-decoration: underline wavy #ef4444;
    text-underline-offset: 4px;
  }

  .ide-cursor {
    display: inline-block;
    width: 2.5px;
    height: 1.2em;
    margin-left: 2px;
    border-radius: 2px;
    background: var(--ide-cursor);
    box-shadow: 0 0 10px var(--ide-cursor), 0 0 22px var(--ide-cursor);
    animation: ide-blink 0.9s steps(2, start) infinite;
  }

  .ide-diag {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-left: 16px;
    padding: 4px 10px;
    border-radius: 6px;
    background: rgba(239, 68, 68, 0.16);
    border: 1px solid rgba(239, 68, 68, 0.34);
    color: #f87171;
    font-size: 0.74rem;
    font-weight: 600;
    letter-spacing: 0.01em;
    text-shadow: none;
    animation: diag-pop 0.22s cubic-bezier(0.2, 0.9, 0.3, 1);
  }

  .code-stage:not(.is-dark) .ide-diag {
    background: rgba(239, 68, 68, 0.12);
    color: #dc2626;
  }

  .diag-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #ef4444;
  }

  @keyframes ide-blink {
    0%, 49% { opacity: 1; }
    50%, 100% { opacity: 0.25; }
  }

  @keyframes diag-pop {
    from { opacity: 0; transform: translateX(8px) scale(0.95); }
    to { opacity: 1; transform: translateX(0) scale(1); }
  }
</style>
