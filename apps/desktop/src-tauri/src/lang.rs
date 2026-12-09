//! Texts the Rust side shows itself: the tray menu and tray tooltips. The
//! settings window and the HUD translate their own texts (`ui/*.html`); all
//! three follow `AppConfig.ui_language` ("en" | "ru", anything else = English).

use tauri::menu::MenuItem;
use tauri::{AppHandle, Manager, Wry};

pub struct TrayText {
    pub toggle: &'static str,
    pub settings: &'static str,
    pub copy_latest: &'static str,
    pub restart_gateway: &'static str,
    pub quit: &'static str,
    pub tooltip_idle: &'static str,
    pub tooltip_recording: &'static str,
    pub tooltip_transcribing: &'static str,
}

const EN: TrayText = TrayText {
    toggle: "Start/Stop Dictation",
    settings: "Settings…",
    copy_latest: "Copy Latest Transcript",
    restart_gateway: "Restart Gateway",
    quit: "Quit Whispr",
    tooltip_idle: "Whispr — voice to text anywhere",
    tooltip_recording: "Whispr — recording… (press the hotkey to stop)",
    tooltip_transcribing: "Whispr — transcribing…",
};

const RU: TrayText = TrayText {
    toggle: "Начать / остановить диктовку",
    settings: "Настройки…",
    copy_latest: "Скопировать последнюю расшифровку",
    restart_gateway: "Перезапустить сервер",
    quit: "Выйти из Whispr",
    tooltip_idle: "Whispr — голос в текст в любой программе",
    tooltip_recording: "Whispr — идёт запись… (горячая клавиша останавливает)",
    tooltip_transcribing: "Whispr — распознаю…",
};

pub fn tray_text(lang: &str) -> &'static TrayText {
    if lang.trim().eq_ignore_ascii_case("ru") {
        &RU
    } else {
        &EN
    }
}

/// Handles to the tray menu items, kept so their labels can follow a
/// language change without rebuilding the menu.
pub struct TrayMenu {
    pub toggle: MenuItem<Wry>,
    pub settings: MenuItem<Wry>,
    pub copy_latest: MenuItem<Wry>,
    pub restart_gateway: MenuItem<Wry>,
    pub quit: MenuItem<Wry>,
}

/// Relabel the tray menu and its idle tooltip for `lang`.
pub fn apply_tray_language(app: &AppHandle, lang: &str) {
    let text = tray_text(lang);
    if let Some(menu) = app.try_state::<TrayMenu>() {
        let _ = menu.toggle.set_text(text.toggle);
        let _ = menu.settings.set_text(text.settings);
        let _ = menu.copy_latest.set_text(text.copy_latest);
        let _ = menu.restart_gateway.set_text(text.restart_gateway);
        let _ = menu.quit.set_text(text.quit);
    }
    if let Some(tray) = app.tray_by_id("whispr-tray") {
        let _ = tray.set_tooltip(Some(text.tooltip_idle));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_falls_back_to_english() {
        assert_eq!(tray_text("ru").quit, RU.quit);
        assert_eq!(tray_text(" RU ").quit, RU.quit);
        assert_eq!(tray_text("en").quit, EN.quit);
        assert_eq!(tray_text("").quit, EN.quit);
        assert_eq!(tray_text("de").quit, EN.quit);
    }
}
