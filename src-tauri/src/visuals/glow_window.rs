use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Monitor, Position, Size, WebviewUrl, WebviewWindowBuilder};

fn default_blur() -> f32 {
    0.42
}

fn default_color_mode() -> String {
    String::from("album")
}

fn default_color_1() -> String {
    String::from("#ff3b30")
}

fn default_color_2() -> String {
    String::from("#ff9500")
}

fn default_monitor_mode() -> String {
    String::from("app")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlowConfig {
    pub enabled: bool,
    pub intensity: f32,
    pub thickness: f32,
    #[serde(default = "default_blur")]
    pub blur: f32,
    #[serde(default = "default_color_mode")]
    pub color_mode: String, // "album" | "custom"
    #[serde(default = "default_color_1")]
    pub custom_color_1: String,
    #[serde(default = "default_color_2")]
    pub custom_color_2: String,
    pub react_mode: String, // "pulse" | "spectrum" | "breathe" | "orbit"
    #[serde(default = "default_monitor_mode")]
    pub monitor_mode: String, // "app" | "all" | "monitor"
    pub monitor_index: usize,
}

impl Default for GlowConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            intensity: 0.85,
            thickness: 0.38,
            blur: default_blur(),
            color_mode: default_color_mode(),
            custom_color_1: default_color_1(),
            custom_color_2: default_color_2(),
            react_mode: String::from("pulse"),
            monitor_mode: default_monitor_mode(),
            monitor_index: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub index: usize,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub is_primary: bool,
}

pub const GLOW_WINDOW_LABEL_PREFIX: &str = "glow-overlay-";
pub const LEGACY_GLOW_WINDOW_LABEL: &str = "glow-overlay";

pub fn glow_label_for_monitor(index: usize) -> String {
    format!("{GLOW_WINDOW_LABEL_PREFIX}{index}")
}

fn glow_title_for_label(label: &str) -> String {
    if let Some(idx_s) = label.strip_prefix(GLOW_WINDOW_LABEL_PREFIX) {
        if let Ok(idx) = idx_s.parse::<usize>() {
            return format!("Sonido Edge Glow #{}", idx + 1);
        }
    }
    String::from("Sonido Edge Glow")
}

pub fn active_glow_labels(app: &AppHandle) -> Vec<String> {
    app.webview_windows()
        .keys()
        .filter(|label| {
            label.as_str() == LEGACY_GLOW_WINDOW_LABEL
                || label.starts_with(GLOW_WINDOW_LABEL_PREFIX)
        })
        .cloned()
        .collect()
}

pub fn has_active_glow_window(app: &AppHandle) -> bool {
    !active_glow_labels(app).is_empty()
}

pub fn close_all_glow_windows(app: &AppHandle) {
    for label in active_glow_labels(app) {
        if let Some(win) = app.get_webview_window(&label) {
            let _ = win.close();
        }
    }
}

pub fn list_monitors(app: &AppHandle) -> Vec<MonitorInfo> {
    let primary_name = app
        .primary_monitor()
        .ok()
        .flatten()
        .and_then(|m| m.name().map(|n| n.to_string()));

    let Ok(monitors) = app.available_monitors() else {
        return Vec::new();
    };

    monitors
        .into_iter()
        .enumerate()
        .map(|(index, m)| {
            let raw_name = m
                .name()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("Display {}", index + 1));
            let is_primary = primary_name
                .as_ref()
                .map(|p| p == &raw_name)
                .unwrap_or(index == 0);
            let clean_name = format!(
                "Display {}{} ({}×{})",
                index + 1,
                if is_primary { " · Primary" } else { "" },
                m.size().width,
                m.size().height
            );
            MonitorInfo {
                index,
                name: clean_name,
                width: m.size().width,
                height: m.size().height,
                is_primary,
            }
        })
        .collect()
}

fn find_monitor_containing_main(app: &AppHandle, monitors: &[Monitor]) -> Option<usize> {
    let main = app.get_webview_window("main")?;

    // Prefer exact center-point containment using outer physical coordinates.
    if let (Ok(pos), Ok(size)) = (main.outer_position(), main.outer_size()) {
        let cx = pos.x + (size.width as i32 / 2);
        let cy = pos.y + (size.height as i32 / 2);
        for (idx, m) in monitors.iter().enumerate() {
            let mp = m.position();
            let ms = m.size();
            let in_x = cx >= mp.x && cx < mp.x + ms.width as i32;
            let in_y = cy >= mp.y && cy < mp.y + ms.height as i32;
            if in_x && in_y {
                return Some(idx);
            }
        }
    }

    // Fallback: ask Tauri for main window's current_monitor and match by name + position.
    if let Ok(Some(cur)) = main.current_monitor() {
        let cur_name = cur.name().map(|n| n.to_string());
        let cur_pos = *cur.position();
        for (idx, m) in monitors.iter().enumerate() {
            if m.name().map(|n| n.to_string()) == cur_name && *m.position() == cur_pos {
                return Some(idx);
            }
        }
        for (idx, m) in monitors.iter().enumerate() {
            if *m.position() == cur_pos {
                return Some(idx);
            }
        }
    }

    None
}

pub fn resolve_target_monitor_indices(app: &AppHandle, config: &GlowConfig) -> Vec<usize> {
    if !config.enabled {
        return Vec::new();
    }
    let Ok(monitors) = app.available_monitors() else {
        return Vec::new();
    };
    if monitors.is_empty() {
        return Vec::new();
    }

    match config.monitor_mode.as_str() {
        "all" => (0..monitors.len()).collect(),
        "app" => {
            let idx = find_monitor_containing_main(app, &monitors).unwrap_or(0);
            vec![idx.min(monitors.len() - 1)]
        }
        _ => {
            let idx = if config.monitor_index < monitors.len() {
                config.monitor_index
            } else {
                0
            };
            vec![idx]
        }
    }
}

/// Synchronizes glow overlay windows to match `config` (`"app"`, `"all"`, or `"monitor"`).
/// Returns the active glow window labels so callers can prune stale audio-frame channels.
pub fn apply_glow_window(app: &AppHandle, config: &GlowConfig) -> Result<Vec<String>, String> {
    let monitors = app.available_monitors().map_err(|e| e.to_string())?;
    let target_indices = resolve_target_monitor_indices(app, config);
    let desired_labels: HashSet<String> = target_indices
        .iter()
        .map(|&idx| glow_label_for_monitor(idx))
        .collect();

    for existing_label in active_glow_labels(app) {
        if !desired_labels.contains(&existing_label) {
            if let Some(win) = app.get_webview_window(&existing_label) {
                let _ = win.close();
            }
        }
    }

    let mut active_labels = Vec::with_capacity(target_indices.len());
    for idx in target_indices {
        let Some(target_monitor) = monitors.get(idx) else {
            continue;
        };
        let label = glow_label_for_monitor(idx);
        let title = glow_title_for_label(&label);

        let pos = *target_monitor.position();
        let full_size = *target_monitor.size();
        let scale = target_monitor.scale_factor();
        // 1px shorter than full monitor height prevents Windows 10/11 DWM from promoting
        // the transparent overlay into an opaque fullscreen-optimized swapchain.
        let overlay_size = tauri::PhysicalSize::new(
            full_size.width,
            full_size.height.saturating_sub(1),
        );
        let logical_w = (overlay_size.width as f64 / scale).max(320.0);
        let logical_h = (overlay_size.height as f64 / scale).max(240.0);
        let logical_x = pos.x as f64 / scale;
        let logical_y = pos.y as f64 / scale;

        if let Some(existing) = app.get_webview_window(&label) {
            let same_pos = existing.outer_position().ok().map(|p| p == pos).unwrap_or(false);
            let same_size = existing
                .outer_size()
                .ok()
                .map(|s| s == overlay_size)
                .unwrap_or(false);
            if !same_pos {
                let _ = existing.set_position(Position::Physical(pos));
            }
            if !same_size {
                let _ = existing.set_size(Size::Physical(overlay_size));
            }
            let _ = app.emit_to(label.as_str(), "sonido://glow-config", config);
            active_labels.push(label);
            continue;
        }

        let win = WebviewWindowBuilder::new(
            app,
            label.as_str(),
            WebviewUrl::App("glow.html".into()),
        )
        .title(&title)
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .resizable(false)
        .focused(false)
        .position(logical_x, logical_y)
        .inner_size(logical_w, logical_h)
        .build()
        .map_err(|e| format!("Failed creating glow overlay window ({label}): {e}"))?;

        let _ = win.set_position(Position::Physical(pos));
        let _ = win.set_size(Size::Physical(overlay_size));
        let _ = win.set_ignore_cursor_events(true);
        let _ = win.set_always_on_top(true);
        let _ = win.show();
        active_labels.push(label);
    }

    if !active_labels.is_empty() {
        reassert_glow_topmost(app);
    }

    Ok(active_labels)
}

#[cfg(target_os = "windows")]
mod win_zorder {
    use std::ffi::c_void;

    const GW_HWNDPREV: u32 = 3;
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOREDRAW: u32 = 0x0008;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const HWND_TOPMOST: *mut c_void = (-1isize) as *mut c_void;
    const HWND_NOTOPMOST: *mut c_void = (-2isize) as *mut c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowExW(
            hwnd_parent: *mut c_void,
            hwnd_child_after: *mut c_void,
            lpsz_class: *const u16,
            lpsz_window: *const u16,
        ) -> *mut c_void;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, lpdw_process_id: *mut u32) -> u32;
        fn GetWindow(hwnd: *mut c_void, u_cmd: u32) -> *mut c_void;
        fn GetClassNameW(hwnd: *mut c_void, lp_class_name: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowLongW(hwnd: *mut c_void, n_index: i32) -> i32;
        fn SetWindowPos(
            hwnd: *mut c_void,
            hwnd_insert_after: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
    }

    fn find_own_window_by_title(title: &str) -> *mut c_void {
        let mut wide: Vec<u16> = title.encode_utf16().collect();
        wide.push(0);
        // SAFETY: Querying process ID and enumerating top-level windows with a
        // null-terminated UTF-16 title string.
        unsafe {
            let own_pid = GetCurrentProcessId();
            let mut prev = std::ptr::null_mut();
            for _ in 0..32 {
                let hwnd = FindWindowExW(
                    std::ptr::null_mut(),
                    prev,
                    std::ptr::null(),
                    wide.as_ptr(),
                );
                if hwnd.is_null() {
                    break;
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, &mut pid);
                if pid == own_pid {
                    return hwnd;
                }
                prev = hwnd;
            }
            std::ptr::null_mut()
        }
    }

    fn is_taskbar_above(hwnd: *mut c_void) -> bool {
        let mut class_buf = [0u16; 64];
        // SAFETY: Walking top-level sibling HWNDs upward in Z-order using GW_HWNDPREV.
        unsafe {
            let mut cur = GetWindow(hwnd, GW_HWNDPREV);
            for _ in 0..128 {
                if cur.is_null() {
                    break;
                }
                let len = GetClassNameW(cur, class_buf.as_mut_ptr(), class_buf.len() as i32);
                if len > 0 {
                    let name = String::from_utf16_lossy(&class_buf[..len as usize]);
                    if name == "Shell_TrayWnd" || name == "Shell_SecondaryTrayWnd" {
                        return true;
                    }
                }
                cur = GetWindow(cur, GW_HWNDPREV);
            }
            false
        }
    }

    /// Checks whether the glow overlay lost its topmost position relative to the
    /// Windows taskbar and cycles NOTOPMOST -> TOPMOST so Windows re-inserts it
    /// at the very front of the topmost band.
    pub fn ensure_above_taskbar(title: &str) -> bool {
        let hwnd = find_own_window_by_title(title);
        if hwnd.is_null() {
            return false;
        }
        // SAFETY: Valid HWND owned by the current process.
        unsafe {
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let missing_topmost = (ex_style & WS_EX_TOPMOST) == 0;
            if missing_topmost || is_taskbar_above(hwnd) {
                let base_flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, base_flags | SWP_NOREDRAW);
                SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, base_flags | SWP_SHOWWINDOW);
                return true;
            }
        }
        false
    }
}

/// Re-asserts topmost + click-through flags on all active glow windows on the UI
/// thread so clicking the Windows Start button or taskbar never hides any edge glow.
pub fn reassert_glow_topmost(app: &AppHandle) {
    let labels = active_glow_labels(app);
    if labels.is_empty() {
        return;
    }
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        for label in labels {
            let Some(win) = app_handle.get_webview_window(&label) else {
                continue;
            };
            let title = glow_title_for_label(&label);
            #[cfg(target_os = "windows")]
            let promoted = win_zorder::ensure_above_taskbar(&title);
            #[cfg(not(target_os = "windows"))]
            let promoted = {
                let _ = title;
                false
            };

            if promoted {
                let _ = win.set_always_on_top(true);
                let _ = win.set_ignore_cursor_events(true);
            }
        }
    });
}
