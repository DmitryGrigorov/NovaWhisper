//! Texts the Rust side shows itself: the tray menu and tray tooltips. The
//! settings window and the HUD translate their own texts (`ui/*.html`); all
//! three follow `AppConfig.ui_language` ("en" | "ru", anything else = English).

pub struct TrayText {
    pub start: &'static str,
    pub stop: &'static str,
    pub copy_latest: &'static str,
    pub model: &'static str,
    pub language: &'static str,
    pub auto_language: &'static str,
    pub open: &'static str,
    pub restart_gateway: &'static str,
    pub quit: &'static str,
    pub tooltip_idle: &'static str,
    pub tooltip_recording: &'static str,
    pub tooltip_transcribing: &'static str,
}

const EN: TrayText = TrayText {
    start: "Start Dictation",
    stop: "Stop Dictation",
    copy_latest: "Copy Latest Transcript",
    model: "Model",
    language: "Dictation Language",
    auto_language: "Auto-detect",
    open: "Open Whispr",
    restart_gateway: "Restart Speech Server",
    quit: "Quit Whispr",
    tooltip_idle: "Whispr — voice to text anywhere",
    tooltip_recording: "Whispr — recording… (press the hotkey to stop)",
    tooltip_transcribing: "Whispr — transcribing…",
};

const RU: TrayText = TrayText {
    start: "Начать диктовку",
    stop: "Остановить диктовку",
    copy_latest: "Скопировать последнюю расшифровку",
    model: "Модель",
    language: "Язык диктовки",
    auto_language: "Определять автоматически",
    open: "Открыть Whispr",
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
