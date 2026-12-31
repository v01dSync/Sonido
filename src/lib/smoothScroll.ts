interface ScrollAnim {
  targetY: number;
  targetX: number;
  curY: number;
  curX: number;
  lastAppliedY: number;
  lastAppliedX: number;
  lastTime: number;
  rafId: number;
}

const activeAnims = new WeakMap<HTMLElement, ScrollAnim>();

const REDUCED_MOTION =
  typeof window !== "undefined" &&
  window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

function canScrollAxis(overflow: string, scrollSize: number, clientSize: number): boolean {
  return (overflow === "auto" || overflow === "scroll" || overflow === "overlay") && scrollSize > clientSize + 1;
}

function findScrollContainer(
  start: EventTarget | null,
  axis: "y" | "x",
  delta: number,
): HTMLElement | null {
  let node = start instanceof HTMLElement ? start : start instanceof Node ? start.parentElement : null;
  while (node && node !== document.body && node !== document.documentElement) {
    if (node.dataset.nativeScroll !== undefined) return null;
    const style = window.getComputedStyle(node);
    if (axis === "y") {
      if (canScrollAxis(style.overflowY, node.scrollHeight, node.clientHeight)) {
        const atTop = node.scrollTop <= 0 && delta < 0;
        const atBottom = node.scrollTop + node.clientHeight >= node.scrollHeight - 1 && delta > 0;
        if (!atTop && !atBottom) return node;
      }
    } else if (canScrollAxis(style.overflowX, node.scrollWidth, node.clientWidth)) {
      const atLeft = node.scrollLeft <= 0 && delta < 0;
      const atRight = node.scrollLeft + node.clientWidth >= node.scrollWidth - 1 && delta > 0;
      if (!atLeft && !atRight) return node;
    }
    node = node.parentElement;
  }
  return null;
}

function normalizeDelta(raw: number, deltaMode: number, pageSize: number): number {
  if (deltaMode === 1) return raw * 32; // DOM_DELTA_LINE
  if (deltaMode === 2) return raw * Math.max(120, pageSize * 0.85); // DOM_DELTA_PAGE
  return raw;
}

export function cancelSmoothScroll(el: HTMLElement | null): void {
  if (!el) return;
  const st = activeAnims.get(el);
  if (st) {
    if (st.rafId) cancelAnimationFrame(st.rafId);
    activeAnims.delete(el);
  }
}

/**
 * Installs a lightweight, frame-rate independent inertial wheel smoother globally
 * across every scrollable panel, list, popover, sidebar, modal, and horizontal shelf.
 * Leaves pinch-zoom, Low-End mode, form controls, and fine trackpad gestures untouched.
 */
export function initSmoothScroll(): () => void {
  const onWheel = (e: WheelEvent) => {
    if (e.defaultPrevented || e.ctrlKey || e.metaKey || REDUCED_MOTION) return;
    if (document.documentElement.dataset.lowEnd === "true") return;

    const target = e.target as HTMLElement | null;
    if (target) {
      const tag = target.tagName;
      if (tag === "SELECT" || tag === "INPUT") return;
      if (tag === "TEXTAREA" && target.scrollHeight > target.clientHeight) return;
    }

    const rawX = e.shiftKey && Math.abs(e.deltaY) > Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
    const rawY = e.shiftKey && Math.abs(e.deltaY) > Math.abs(e.deltaX) ? 0 : e.deltaY;
    const isHorizontal = Math.abs(rawX) > Math.abs(rawY);
    const axis: "x" | "y" = isHorizontal ? "x" : "y";
    const primaryRaw = isHorizontal ? rawX : rawY;
    if (primaryRaw === 0) return;

    // Preserve native 1:1 precision for tiny trackpad pixel micro-deltas
    if (e.deltaMode === 0 && Math.abs(primaryRaw) < 16) return;

    const el = findScrollContainer(e.target, axis, primaryRaw);
    if (!el) return;

    const pageSize = axis === "y" ? el.clientHeight : el.clientWidth;
    const delta = normalizeDelta(primaryRaw, e.deltaMode, pageSize);
    const maxY = Math.max(0, el.scrollHeight - el.clientHeight);
    const maxX = Math.max(0, el.scrollWidth - el.clientWidth);

    let st = activeAnims.get(el);
    if (st) {
      // If user dragged the scrollbar or code jumped scroll position, resync immediately
      const jumpedY = Math.abs(el.scrollTop - st.lastAppliedY) > 6;
      const jumpedX = Math.abs(el.scrollLeft - st.lastAppliedX) > 6;
      if (jumpedY || jumpedX) {
        st.curY = el.scrollTop;
        st.curX = el.scrollLeft;
        st.targetY = el.scrollTop;
        st.targetX = el.scrollLeft;
      }
    } else {
      st = {
        targetY: el.scrollTop,
        targetX: el.scrollLeft,
        curY: el.scrollTop,
        curX: el.scrollLeft,
        lastAppliedY: el.scrollTop,
        lastAppliedX: el.scrollLeft,
        lastTime: performance.now(),
        rafId: 0,
      };
      activeAnims.set(el, st);
    }

    if (axis === "y") {
      st.targetY = Math.min(maxY, Math.max(0, st.targetY + delta));
    } else {
      st.targetX = Math.min(maxX, Math.max(0, st.targetX + delta));
    }

    e.preventDefault();

    if (!st.rafId) {
      st.lastTime = performance.now();
      const step = (now: number) => {
        const cur = activeAnims.get(el);
        if (!cur) return;

        // Abort if user scrolled externally (e.g. scrollbar drag)
        if (
          Math.abs(el.scrollTop - cur.lastAppliedY) > 6 ||
          Math.abs(el.scrollLeft - cur.lastAppliedX) > 6
        ) {
          activeAnims.delete(el);
          return;
        }

        const dt = Math.min(0.05, Math.max(0.001, (now - cur.lastTime) / 1000));
        cur.lastTime = now;
        const alpha = 1 - Math.exp(-dt * 11.5);

        const maxScrollY = Math.max(0, el.scrollHeight - el.clientHeight);
        const maxScrollX = Math.max(0, el.scrollWidth - el.clientWidth);
        cur.targetY = Math.min(maxScrollY, Math.max(0, cur.targetY));
        cur.targetX = Math.min(maxScrollX, Math.max(0, cur.targetX));

        const diffY = cur.targetY - cur.curY;
        const diffX = cur.targetX - cur.curX;

        if (Math.abs(diffY) < 0.35 && Math.abs(diffX) < 0.35) {
          el.scrollTop = cur.targetY;
          el.scrollLeft = cur.targetX;
          activeAnims.delete(el);
          return;
        }

        cur.curY += diffY * alpha;
        cur.curX += diffX * alpha;
        el.scrollTop = cur.curY;
        el.scrollLeft = cur.curX;
        cur.lastAppliedY = el.scrollTop;
        cur.lastAppliedX = el.scrollLeft;

        cur.rafId = requestAnimationFrame(step);
      };
      st.rafId = requestAnimationFrame(step);
    }
  };

  window.addEventListener("wheel", onWheel, { passive: false, capture: true });
  return () => {
    window.removeEventListener("wheel", onWheel, { capture: true });
  };
}
