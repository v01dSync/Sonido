import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

interface YtmCipherRequestPayload {
  reqId: number;
  jsUrl: string;
  baseJs: string | null;
  alrFn: string;
  rawUrl: string;
  sp: string;
  s: string;
}

interface SandboxResponse {
  type?: string;
  reqId?: number;
  url?: string;
  error?: string;
}

function buildSandboxHtml(): string {
  const closeScript = "</" + "script>";
  return `<!doctype html>
<html>
<head><meta charset="utf-8"></head>
<body>
<script>
(() => {
  const compiled = new Map();
  const memStore = () => ({
    getItem: () => null,
    setItem: () => {},
    removeItem: () => {},
    clear: () => {},
  });

  function makeSandboxWindow() {
    const sb = {
      document: {
        createElement: () => ({
          style: {},
          setAttribute: () => {},
          appendChild: () => {},
          getElementsByTagName: () => [],
        }),
        getElementsByTagName: () => [],
        addEventListener: () => {},
        domain: "music.youtube.com",
        URL: "https://music.youtube.com/",
        referrer: "",
        cookie: "",
      },
      location: {
        href: "https://music.youtube.com/",
        hostname: "music.youtube.com",
        protocol: "https:",
        origin: "https://music.youtube.com",
        search: "",
        hash: "",
      },
      navigator: {
        userAgent: navigator.userAgent,
        platform: "Win32",
        language: "en-US",
        languages: ["en-US"],
      },
      screen: { width: 1920, height: 1080 },
      performance: { now: () => Date.now(), timing: {} },
      XMLHttpRequest: function () {},
      fetch: () => Promise.reject(new Error("blocked")),
      localStorage: memStore(),
      sessionStorage: memStore(),
      setTimeout: window.setTimeout.bind(window),
      clearTimeout: window.clearTimeout.bind(window),
      setInterval: window.setInterval.bind(window),
      clearInterval: window.clearInterval.bind(window),
      URL,
      URLSearchParams,
      TextDecoder,
      TextEncoder,
      Uint8Array,
      Int32Array,
      ArrayBuffer,
      DataView,
      console,
      Math,
      Date,
      JSON,
      RegExp,
      Error,
      Promise,
      Map,
      Set,
      Symbol,
      Reflect,
      Proxy,
      WeakMap,
      WeakSet,
      encodeURIComponent,
      decodeURIComponent,
      encodeURI,
      decodeURI,
      parseInt,
      parseFloat,
      isNaN,
      isFinite,
      atob: window.atob.bind(window),
      btoa: window.btoa.bind(window),
    };
    sb.window = sb;
    sb.self = sb;
    sb.globalThis = sb;
    sb.document.defaultView = sb;
    return sb;
  }

  function compileSigFn(baseJs, alrFn) {
    const patched = baseJs.replace(
      /\\}\\)\\(_yt_player\\);\\s*$/,
      ";g.__sonido_sig=" + alrFn + ";})(_yt_player);"
    );
    if (!patched.includes("__sonido_sig")) {
      throw new Error("Could not patch _yt_player tail in base.js");
    }
    const sb = makeSandboxWindow();
    const runner = new Function(
      "window",
      "self",
      "globalThis",
      "document",
      "location",
      "navigator",
      "screen",
      "performance",
      "XMLHttpRequest",
      "fetch",
      "localStorage",
      "sessionStorage",
      patched + "\\nreturn _yt_player.__sonido_sig;"
    );
    const sigFn = runner(
      sb,
      sb,
      sb,
      sb.document,
      sb.location,
      sb.navigator,
      sb.screen,
      sb.performance,
      sb.XMLHttpRequest,
      sb.fetch,
      sb.localStorage,
      sb.sessionStorage
    );
    if (typeof sigFn !== "function") {
      throw new Error("Decipher entry function missing after base.js eval");
    }
    return sigFn;
  }

  window.addEventListener("message", (ev) => {
    if (ev.source !== window.parent) return;
    const data = ev.data;
    if (!data || data.type !== "eval-ytm") return;
    const { reqId, jsUrl, baseJs, alrFn, rawUrl, sp, s } = data;
    try {
      let sigFn = compiled.get(jsUrl);
      if (!sigFn) {
        if (!baseJs) {
          window.parent.postMessage({ type: "eval-ytm-res", reqId, error: "NEED_BASE_JS" }, "*");
          return;
        }
        sigFn = compileSigFn(baseJs, alrFn);
        compiled.set(jsUrl, sigFn);
      }
      const urlObj = sigFn(rawUrl, sp || "", s || "");
      if (!urlObj || typeof urlObj !== "object") {
        throw new Error("Unexpected decipher return value");
      }
      const proto = Object.getPrototypeOf(urlObj);
      let finalUrl = "";
      for (const key of Object.getOwnPropertyNames(proto)) {
        if (key === "constructor") continue;
        const fn = urlObj[key];
        if (typeof fn === "function" && fn.length === 0) {
          try {
            const candidate = String(fn.call(urlObj));
            if (candidate.startsWith("http")) {
              finalUrl = candidate;
              break;
            }
          } catch {}
        }
      }
      if (!finalUrl) {
        throw new Error("Could not serialize deciphered URL object");
      }
      window.parent.postMessage({ type: "eval-ytm-res", reqId, url: finalUrl }, "*");
    } catch (err) {
      window.parent.postMessage({ type: "eval-ytm-res", reqId, error: String(err) }, "*");
    }
  });

  window.parent.postMessage({ type: "ytm-sandbox-ready" }, "*");
})();
${closeScript}
</body>
</html>`;
}

/**
 * Initializes an opaque-origin sandboxed iframe (`allow-scripts` only) so Rust's YTM WEB_REMIX
 * resolver can evaluate Google's live player `base.js` `sig` + `n` transforms without external tools.
 */
export function initYtmCipherBridge(): () => void {
  if (typeof document === "undefined") return () => {};

  const iframe = document.createElement("iframe");
  iframe.setAttribute("sandbox", "allow-scripts");
  iframe.style.display = "none";
  iframe.setAttribute("aria-hidden", "true");

  let resolveReady: (() => void) | null = null;
  const readyPromise = new Promise<void>((res) => {
    resolveReady = res;
  });

  const pending = new Map<number, (result: { url?: string; error?: string }) => void>();

  const onMessage = (ev: MessageEvent<SandboxResponse>) => {
    if (ev.source !== iframe.contentWindow) return;
    const msg = ev.data;
    if (!msg) return;
    if (msg.type === "ytm-sandbox-ready") {
      resolveReady?.();
      resolveReady = null;
      return;
    }
    if (msg.type === "eval-ytm-res" && typeof msg.reqId === "number") {
      const done = pending.get(msg.reqId);
      if (done) {
        pending.delete(msg.reqId);
        done({ url: msg.url, error: msg.error });
      }
    }
  };

  window.addEventListener("message", onMessage);
  iframe.srcdoc = buildSandboxHtml();
  document.body.appendChild(iframe);

  let disposed = false;
  let unlisten: UnlistenFn | null = null;

  listen<YtmCipherRequestPayload>("sonido://ytm-cipher-req", async (event) => {
    if (disposed) return;
    const payload = event.payload;
    await readyPromise;
    if (disposed || !iframe.contentWindow) {
      await invoke("submit_ytm_cipher_result", {
        reqId: payload.reqId,
        url: null,
        error: "YTM cipher sandbox unavailable",
      }).catch(() => {});
      return;
    }

    const res = await new Promise<{ url?: string; error?: string }>((resolve) => {
      const timer = window.setTimeout(() => {
        pending.delete(payload.reqId);
        resolve({ error: "YTM cipher sandbox timed out" });
      }, 10000);
      pending.set(payload.reqId, (r) => {
        window.clearTimeout(timer);
        resolve(r);
      });
      iframe.contentWindow!.postMessage({ type: "eval-ytm", ...payload }, "*");
    });

    if (!disposed) {
      await invoke("submit_ytm_cipher_result", {
        reqId: payload.reqId,
        url: res.url ?? null,
        error: res.error ?? null,
      }).catch(() => {});
    }
  })
    .then((u) => {
      if (disposed) {
        u();
      } else {
        unlisten = u;
      }
    })
    .catch(() => {});

  return () => {
    disposed = true;
    unlisten?.();
    window.removeEventListener("message", onMessage);
    for (const done of pending.values()) {
      done({ error: "YTM cipher bridge disposed" });
    }
    pending.clear();
    iframe.remove();
  };
}
