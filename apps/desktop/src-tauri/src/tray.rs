//! The tray icon and its menu.
//!
//! Left click opens the settings window; the menu (right click) starts and
//! stops dictation, copies the latest transcript and switches the model and
//! the dictation language without opening the window. Labels follow
//! `AppConfig.ui_language` and the recording state; `refresh` redraws them
//! from the saved config, so it is safe to call after any change.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, Manager, Wry};
use whispr_core::AppConfig;

use crate::dictation::{self, EVENT};
use crate::lang::{self, TrayText};

pub const TRAY_ID: &str = "whispr-tray";

/// Models offered in the tray: the ones recommended in the settings window.
const MODELS: [(&str, &str); 4] = [
    ("large-v3-turbo", "Large v3 Turbo"),
    ("large-v3", "Large v3"),
    ("distil-large-v3.5", "Distil Large v3.5"),
    ("small", "Small"),
];
/// Dictation languages offered in the tray; "auto" is labelled per language.
const LANGUAGES: [(&str, &str); 3] = [("auto", ""), ("ru", "Русский"), ("en", "English")];

static RECORDING: AtomicBool = AtomicBool::new(false);

/// Handles to the menu items, kept so they can be relabelled and re-checked.
pub struct TrayMenu {
    toggle: MenuItem<Wry>,
    copy_latest: MenuItem<Wry>,
    model: Submenu<Wry>,
    models: Vec<(String, CheckMenuItem<Wry>)>,
    language: Submenu<Wry>,
    languages: Vec<(String, CheckMenuItem<Wry>)>,
    open: MenuItem<Wry>,
    restart_gateway: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

/// "ctrl+shift+space" -> "Ctrl+Shift+Space"
pub fn pretty_hotkey(hotkey: &str) -> String {
    hotkey
        .split('+')
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(|key| {
            let mut chars = key.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// A menu label with the hotkey that does the same, when there is one.
fn with_hotkey(label: &str, hotkey: &str) -> String {
    let hotkey = pretty_hotkey(hotkey);
    if hotkey.is_empty() {
        label.to_string()
    } else {
        format!("{label}  ({hotkey})")
    }
}

fn toggle_label(text: &TrayText, recording: bool, hotkey: &str) -> String {
    with_hotkey(if recording { text.stop } else { text.start }, hotkey)
}

/// The fixed choices plus the configured one when it is not among them.
fn choices(fixed: &[(&str, &str)], current: &str) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = fixed
        .iter()
        .map(|(id, label)| (id.to_string(), label.to_string()))
        .collect();
    if !current.is_empty() && !fixed.iter().any(|(id, _)| *id == current) {
        all.push((current.to_string(), current.to_string()));
    }
    all
}

fn language_label(text: &TrayText, id: &str, label: &str) -> String {
    if id == "auto" {
        text.auto_language.to_string()
    } else {
        label.to_string()
    }
}

pub fn build(app: &App) -> tauri::Result<()> {
    let cfg = AppConfig::load();
    let text = lang::tray_text(&cfg.ui_language);
    let none = None::<&str>;

    let toggle = MenuItem::with_id(app, "toggle", text.start, true, none)?;
    let copy_latest = MenuItem::with_id(app, "copy-latest", text.copy_latest, true, none)?;
    let open = MenuItem::with_id(app, "open", text.open, true, none)?;
    let restart_gateway =
        MenuItem::with_id(app, "restart-gateway", text.restart_gateway, true, none)?;
    let quit = MenuItem::with_id(app, "quit", text.quit, true, none)?;

    let model = Submenu::with_id(app, "model", text.model, true)?;
    let mut models = Vec::new();
    for (id, label) in choices(&MODELS, &cfg.whisper_model) {
        let item = CheckMenuItem::with_id(app, format!("model:{id}"), label, true, false, none)?;
        model.append(&item)?;
        models.push((id, item));
    }
    let language = Submenu::with_id(app, "language", text.language, true)?;
    let mut languages = Vec::new();
    for (id, label) in choices(&LANGUAGES, &cfg.language) {
        let label = language_label(text, &id, &label);
        let item = CheckMenuItem::with_id(app, format!("language:{id}"), label, true, false, none)?;
        language.append(&item)?;
        languages.push((id, item));
    }

    let menu = Menu::with_items(
        app,
        &[
            &toggle,
            &copy_latest,
            &PredefinedMenuItem::separator(app)?,
            &model,
            &language,
            &PredefinedMenuItem::separator(app)?,
            &open,
            &restart_gateway,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(app.default_window_icon().unwrap().clone())
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip(text.tooltip_idle)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::show_settings(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            "toggle" => {
                let app = app.clone();
                std::thread::spawn(move || {
                    let _ = dictation::toggle(&app);
                });
            }
            "copy-latest" => {
                let app = app.clone();
                std::thread::spawn(move || dictation::copy_latest(&app));
            }
            "open" => crate::show_settings(app),
            "restart-gateway" => crate::gateway::restart(app),
            "quit" => app.exit(0),
            id => {
                if let Some(model) = id.strip_prefix("model:") {
                    let model = model.to_string();
                    choose(app, move |cfg| cfg.whisper_model = model);
                } else if let Some(language) = id.strip_prefix("language:") {
                    let language = language.to_string();
                    choose(app, move |cfg| cfg.language = language);
                }
            }
        })
        .build(app)?;

    app.manage(TrayMenu {
        toggle,
        copy_latest,
        model,
        models,
        language,
        languages,
        open,
        restart_gateway,
        quit,
    });
    refresh(app.handle());
    Ok(())
}

/// Save a setting picked in the menu, exactly as the settings window would,
/// and tell the window so its form does not keep the old value.
fn choose(app: &AppHandle, change: impl FnOnce(&mut AppConfig)) {
    let mut cfg = AppConfig::load();
    change(&mut cfg);
    if let Err(e) = crate::apply_config(app, cfg) {
        tracing::warn!("tray: could not save the setting: {e}");
    }
    let _ = app.emit(EVENT, json!({"kind": "config"}));
    // A click flips the check mark by itself; put the marks where the saved
    // config says they belong.
    refresh(app);
}

/// Redraw every label and check mark from the saved config.
pub fn refresh(app: &AppHandle) {
    let cfg = AppConfig::load();
    let text = lang::tray_text(&cfg.ui_language);
    let recording = RECORDING.load(Ordering::SeqCst);
    if let Some(menu) = app.try_state::<TrayMenu>() {
        let _ = menu
            .toggle
            .set_text(toggle_label(text, recording, &cfg.hotkey));
        let _ = menu
            .copy_latest
            .set_text(with_hotkey(text.copy_latest, &cfg.copy_latest_hotkey));
        let _ = menu.model.set_text(text.model);
        let _ = menu.language.set_text(text.language);
        let _ = menu.open.set_text(text.open);
        let _ = menu.restart_gateway.set_text(text.restart_gateway);
        let _ = menu.quit.set_text(text.quit);
        for (id, item) in &menu.models {
            let _ = item.set_checked(*id == cfg.whisper_model);
        }
        let language = if cfg.language.is_empty() {
            "auto"
        } else {
            cfg.language.as_str()
        };
        for (id, item) in &menu.languages {
            let _ = item.set_checked(id == language);
            if id == "auto" {
                let _ = item.set_text(text.auto_language);
            }
        }
    }
    if !recording {
        if let Some(tray) = app.tray_by_id(TRAY_ID) {
            let _ = tray.set_tooltip(Some(text.tooltip_idle));
        }
    }
}

/// Dictation started or stopped: the first menu item says what a click does.
pub fn set_recording(app: &AppHandle, recording: bool) {
    if RECORDING.swap(recording, Ordering::SeqCst) != recording {
        refresh(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_are_shown_the_way_keys_are_labelled() {
        assert_eq!(pretty_hotkey("ctrl+shift+space"), "Ctrl+Shift+Space");
        assert_eq!(pretty_hotkey(" ctrl + alt+c "), "Ctrl+Alt+C");
        assert_eq!(pretty_hotkey("F9"), "F9");
        assert_eq!(pretty_hotkey(""), "");
    }

    #[test]
    fn first_item_says_what_a_click_does() {
        let en = lang::tray_text("en");
        assert_eq!(
            toggle_label(en, false, "ctrl+space"),
            "Start Dictation  (Ctrl+Space)"
        );
        assert_eq!(
            toggle_label(en, true, "ctrl+space"),
            "Stop Dictation  (Ctrl+Space)"
        );
        assert_eq!(toggle_label(en, false, ""), "Start Dictation");
        let ru = lang::tray_text("ru");
        assert!(toggle_label(ru, true, "").starts_with("Остановить"));
    }

    #[test]
    fn a_custom_setting_is_offered_next_to_the_fixed_ones() {
        let ids = |list: Vec<(String, String)>| -> Vec<String> {
            list.into_iter().map(|(id, _)| id).collect()
        };
        assert_eq!(ids(choices(&MODELS, "small")).len(), MODELS.len());
        assert_eq!(ids(choices(&MODELS, "")).len(), MODELS.len());
        let with_custom = ids(choices(&MODELS, "Systran/faster-whisper-medium"));
        assert_eq!(with_custom.len(), MODELS.len() + 1);
        assert_eq!(with_custom.last().unwrap(), "Systran/faster-whisper-medium");
        assert_eq!(ids(choices(&LANGUAGES, "de")), ["auto", "ru", "en", "de"]);
    }

    #[test]
    fn automatic_language_is_named_in_the_interface_language() {
        assert_eq!(
            language_label(lang::tray_text("ru"), "auto", ""),
            "Определять автоматически"
        );
        assert_eq!(
            language_label(lang::tray_text("en"), "auto", ""),
            "Auto-detect"
        );
        assert_eq!(
            language_label(lang::tray_text("en"), "ru", "Русский"),
            "Русский"
        );
    }
}
