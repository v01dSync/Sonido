import { invoke } from "@tauri-apps/api/core";

export interface WindowsOsInfo {
  isWindows: boolean;
  isWin10: boolean;
  isWin11: boolean;
  build: number;
}

interface NavigatorUAData {
  platform?: string;
  getHighEntropyValues?: (hints: string[]) => Promise<{ platformVersion?: string }>;
}

/**
 * Detects Windows 10 vs Windows 11 accurately using Rust `RtlGetVersion`
 * (immune to compatibility manifest shims), with a WebView2 User-Agent Data fallback.
 */
export async function detectWindowsPlatform(): Promise<WindowsOsInfo> {
  try {
    const info = await invoke<WindowsOsInfo>("get_windows_info");
    if (info && typeof info.isWindows === "boolean") {
      return info;
    }
  } catch {
    // fallback for browser preview / non-Tauri environments
  }

  try {
    const nav = navigator as Navigator & { userAgentData?: NavigatorUAData };
    if (nav.userAgentData?.platform === "Windows" && nav.userAgentData.getHighEntropyValues) {
      const high = await nav.userAgentData.getHighEntropyValues(["platformVersion"]);
      const major = Number.parseInt((high.platformVersion ?? "0").split(".")[0] ?? "0", 10);
      if (major >= 13) {
        return { isWindows: true, isWin10: false, isWin11: true, build: 22000 };
      }
      if (major >= 1 && major < 13) {
        return { isWindows: true, isWin10: true, isWin11: false, build: 19045 };
      }
    }
  } catch {
    // ignore API restrictions
  }

  return { isWindows: false, isWin10: false, isWin11: false, build: 0 };
}
