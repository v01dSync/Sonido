use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::menu::{
    CheckMenuItem, CheckMenuItemBuilder, MenuBuilder, MenuItem, MenuItemBuilder,
    PredefinedMenuItem,
};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalSize, Size};

use crate::models::TrackInfo;

const TRAY_ID: &str = "sonido-main-tray";
const MINI_WIDTH: f64 = 392.0;
const MINI_HEIGHT: f64 = 128.0;
const DEFAULT_MIN_WIDTH: f64 = 820.0;
const DEFAULT_MIN_HEIGHT: f64 = 580.0;
const NORMAL_ZOOM: f64 = 0.84;

const MENU_SHOW_HIDE: &str = "tray_show_hide";
const MENU_MINI_PLAYER: &str = "tray_mini_player";
const MENU_TOGGLE_PLAY: &str = "tray_toggle_play";
const MENU_PREV: &str = "tray_prev";
const MENU_NEXT: &str = "tray_next";
const MENU_MINIMIZE_TO_TRAY: &str = "tray_minimize_to_tray";
const MENU_QUIT: &str = "tray_quit";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrayConfig {
    #[serde(default)]
    pub minimize_to_tray: bool,
}

impl Default for TrayConfig {
    fn default() -> Self {
        Self {
            // Strictly OFF by default so clicking X exits cleanly until user opts in.
            minimize_to_tray: false,
        }
    }
}

#[derive(Debug, Clone)]
struct SavedWindowState {
    size: PhysicalSize<u32>,
    maximized: bool,
}

struct TrayMenuRefs {
    now_playing: MenuItem<tauri::Wry>,
    toggle_play: MenuItem<tauri::Wry>,
    mini_player: CheckMenuItem<tauri::Wry>,
    minimize_to_tray: CheckMenuItem<tauri::Wry>,
}

pub struct TrayManager {
    config_path: PathBuf,
    config: Mutex<TrayConfig>,
    quitting: AtomicBool,
    mini_player: AtomicBool,
    saved_window: Mutex<Option<SavedWindowState>>,
    menu_refs: Mutex<Option<TrayMenuRefs>>,
    tray_icon: Mutex<Option<TrayIcon<tauri::Wry>>>,
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    let clean = input.trim();
    if clean.chars().count() <= max_chars {
        return clean.to_string();
    }
    let prefix: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{prefix}…")
}

pub fn format_tray_label(title: &str, artist: &str) -> String {
    let t = title.trim();
    let a = artist.trim();
    if t.is_empty() {
        return String::from("Sonido — Ready to play");
    }
    if a.is_empty() {
        return truncate_chars(t, 44);
    }
    truncate_chars(&format!("{t} · {a}"), 48)
}

fn load_tray_config(path: &PathBuf) -> TrayConfig {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<TrayConfig>(&raw).ok())
        .unwrap_or_default()
}

fn save_tray_config(path: &PathBuf, cfg: &TrayConfig) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(path, json);
    }
}

pub fn show_and_focus_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub fn hide_main_to_tray(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
}

impl TrayManager {
    pub fn new(config_path: PathBuf) -> Self {
        let initial = load_tray_config(&config_path);
        Self {
            config_path,
            config: Mutex::new(initial),
            quitting: AtomicBool::new(false),
            mini_player: AtomicBool::new(false),
            saved_window: Mutex::new(None),
            menu_refs: Mutex::new(None),
            tray_icon: Mutex::new(None),
        }
    }

    pub fn config(&self) -> TrayConfig {
        self.config
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn set_config(&self, next: TrayConfig) -> TrayConfig {
        if let Ok(mut guard) = self.config.lock() {
            *guard = next.clone();
        }
        save_tray_config(&self.config_path, &next);
        if let Ok(guard) = self.menu_refs.lock() {
            if let Some(ref refs) = *guard {
                let _ = refs.minimize_to_tray.set_checked(next.minimize_to_tray);
            }
        }
        next
    }

    pub fn is_mini_player(&self) -> bool {
        self.mini_player.load(Ordering::Acquire)
    }

    pub fn mark_quitting(&self) {
        self.quitting.store(true, Ordering::Release);
    }

    pub fn should_hide_on_close(&self) -> bool {
        !self.quitting.load(Ordering::Acquire) && self.config().minimize_to_tray
    }

    pub fn update_metadata(&self, track: &TrackInfo) {
        let label = format_tray_label(&track.title, &track.artist);
        if let Ok(guard) = self.menu_refs.lock() {
            if let Some(ref refs) = *guard {
                let _ = refs.now_playing.set_text(&label);
            }
        }
        if let Ok(guard) = self.tray_icon.lock() {
            if let Some(ref icon) = *guard {
                let tooltip = format!("Sonido — {label}");
                let _ = icon.set_tooltip(Some(tooltip));
            }
        }
    }

    pub fn clear_metadata(&self) {
        if let Ok(guard) = self.menu_refs.lock() {
            if let Some(ref refs) = *guard {
                let _ = refs.now_playing.set_text("Sonido — Ready to play");
                let _ = refs.toggle_play.set_text("Play");
            }
        }
        if let Ok(guard) = self.tray_icon.lock() {
            if let Some(ref icon) = *guard {
                let _ = icon.set_tooltip(Some("Sonido"));
            }
        }
    }

    pub fn update_playback(&self, is_playing: bool) {
        if let Ok(guard) = self.menu_refs.lock() {
            if let Some(ref refs) = *guard {
                let _ = refs
                    .toggle_play
                    .set_text(if is_playing { "Pause" } else { "Play" });
            }
        }
    }

    pub fn set_mini_player(&self, app: &AppHandle, enable: bool) -> bool {
        let was_mini = self.mini_player.swap(enable, Ordering::AcqRel);
        if let Ok(guard) = self.menu_refs.lock() {
            if let Some(ref refs) = *guard {
                let _ = refs.mini_player.set_checked(enable);
            }
        }
        if let Some(win) = app.get_webview_window("main") {
            if enable && !was_mini {
                let maximized = win.is_maximized().unwrap_or(false);
                if maximized {
                    let _ = win.unmaximize();
                }
                if let Ok(size) = win.inner_size() {
                    if let Ok(mut saved) = self.saved_window.lock() {
                        *saved = Some(SavedWindowState { size, maximized });
                    }
                }
                let _ = win.set_decorations(false);
                let _ = win.set_maximizable(false);
                let _ = win.set_always_on_top(true);
                let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(320.0, 108.0))));
                let _ = win.set_zoom(1.0);
                let _ = win.set_size(Size::Logical(LogicalSize::new(MINI_WIDTH, MINI_HEIGHT)));
                show_and_focus_main(app);
            } else if !enable && was_mini {
                let _ = win.set_always_on_top(false);
                let _ = win.set_decorations(true);
                let _ = win.set_maximizable(true);
                let _ = win.set_zoom(NORMAL_ZOOM);
                let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(
                    DEFAULT_MIN_WIDTH,
                    DEFAULT_MIN_HEIGHT,
                ))));
                let prev = self.saved_window.lock().ok().and_then(|mut g| g.take());
                if let Some(saved) = prev {
                    if saved.maximized {
                        let _ = win.maximize();
                    } else {
                        let _ = win.set_size(Size::Physical(saved.size));
                    }
                } else {
                    let _ = win.set_size(Size::Logical(LogicalSize::new(1060.0, 720.0)));
                }
                show_and_focus_main(app);
            } else if enable {
                show_and_focus_main(app);
            }
        }
        let _ = app.emit("sonido://mini-player", enable);
        enable
    }

    pub fn init(
        self: &Arc<Self>,
        app: &AppHandle,
        on_quit: Arc<dyn Fn(&AppHandle) + Send + Sync>,
    ) -> tauri::Result<()> {
        let initial_cfg = self.config();

        let now_playing = MenuItemBuilder::with_id("tray_now_playing", "Sonido — Ready to play")
            .enabled(false)
            .build(app)?;
        let sep1 = PredefinedMenuItem::separator(app)?;
        let show_hide = MenuItemBuilder::with_id(MENU_SHOW_HIDE, "Show / Hide Sonido").build(app)?;
        let mini_player = CheckMenuItemBuilder::with_id(MENU_MINI_PLAYER, "Mini Player")
            .checked(self.is_mini_player())
            .build(app)?;
        let sep2 = PredefinedMenuItem::separator(app)?;
        let toggle_play = MenuItemBuilder::with_id(MENU_TOGGLE_PLAY, "Play").build(app)?;
        let prev_item = MenuItemBuilder::with_id(MENU_PREV, "Previous").build(app)?;
        let next_item = MenuItemBuilder::with_id(MENU_NEXT, "Next").build(app)?;
        let sep3 = PredefinedMenuItem::separator(app)?;
        let minimize_to_tray =
            CheckMenuItemBuilder::with_id(MENU_MINIMIZE_TO_TRAY, "Close to System Tray")
                .checked(initial_cfg.minimize_to_tray)
                .build(app)?;
        let sep4 = PredefinedMenuItem::separator(app)?;
        let quit_item = MenuItemBuilder::with_id(MENU_QUIT, "Quit Sonido").build(app)?;

        let menu = MenuBuilder::new(app)
            .items(&[
                &now_playing,
                &sep1,
                &show_hide,
                &mini_player,
                &sep2,
                &toggle_play,
                &prev_item,
                &next_item,
                &sep3,
                &minimize_to_tray,
                &sep4,
                &quit_item,
            ])
            .build()?;

        if let Ok(mut guard) = self.menu_refs.lock() {
            *guard = Some(TrayMenuRefs {
                now_playing,
                toggle_play,
                mini_player,
                minimize_to_tray,
            });
        }

        let mut builder = TrayIconBuilder::with_id(TRAY_ID)
            .tooltip("Sonido")
            .menu(&menu)
            .show_menu_on_left_click(false);

        if let Some(icon) = app.default_window_icon().cloned() {
            builder = builder.icon(icon);
        }

        let tray_for_menu = Arc::clone(self);
        let quit_cb = Arc::clone(&on_quit);
        let tray = builder
            .on_menu_event(move |app, event| match event.id().as_ref() {
                MENU_SHOW_HIDE => {
                    if let Some(win) = app.get_webview_window("main") {
                        let visible = win.is_visible().unwrap_or(false);
                        let minimized = win.is_minimized().unwrap_or(false);
                        if visible && !minimized {
                            hide_main_to_tray(app);
                        } else {
                            show_and_focus_main(app);
                        }
                    }
                }
                MENU_MINI_PLAYER => {
                    let next = !tray_for_menu.is_mini_player();
                    tray_for_menu.set_mini_player(app, next);
                }
                MENU_TOGGLE_PLAY => {
                    let _ = app.emit("sonido://media-key", "toggle");
                }
                MENU_PREV => {
                    let _ = app.emit("sonido://media-key", "previous");
                }
                MENU_NEXT => {
                    let _ = app.emit("sonido://media-key", "next");
                }
                MENU_MINIMIZE_TO_TRAY => {
                    let mut cfg = tray_for_menu.config();
                    cfg.minimize_to_tray = !cfg.minimize_to_tray;
                    let saved = tray_for_menu.set_config(cfg);
                    let _ = app.emit("sonido://tray-config-updated", &saved);
                }
                MENU_QUIT => {
                    tray_for_menu.mark_quitting();
                    quit_cb(app);
                    app.exit(0);
                }
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show_and_focus_main(tray.app_handle());
                }
            })
            .build(app)?;

        if let Ok(mut guard) = self.tray_icon.lock() {
            *guard = Some(tray);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_config_defaults_minimize_to_tray_off() {
        let cfg = TrayConfig::default();
        assert!(!cfg.minimize_to_tray);
    }

    #[test]
    fn tray_config_persists_and_controls_close_behavior() {
        let path = std::env::temp_dir().join("sonido_tray_config_test.json");
        let _ = fs::remove_file(&path);

        let mgr = TrayManager::new(path.clone());
        assert!(!mgr.should_hide_on_close());

        mgr.set_config(TrayConfig {
            minimize_to_tray: true,
        });
        assert!(mgr.should_hide_on_close());

        let reloaded = TrayManager::new(path.clone());
        assert!(reloaded.config().minimize_to_tray);
        assert!(reloaded.should_hide_on_close());

        // Explicit Quit must always exit instead of hiding to tray
        reloaded.mark_quitting();
        assert!(!reloaded.should_hide_on_close());

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn formats_and_truncates_utf8_tray_labels_safely() {
        assert_eq!(format_tray_label("", ""), "Sonido — Ready to play");
        assert_eq!(format_tray_label("Safar", "Bayaan"), "Safar · Bayaan");
        let long_hindi = "ओ सनम ओ जिगर तुमको हो क्या ही खबर बहुत लंबा गाना शीर्षक";
        let formatted = format_tray_label(long_hindi, "Bayaan");
        assert!(formatted.chars().count() <= 48);
        assert!(formatted.ends_with('…'));
    }
}
