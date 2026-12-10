#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod dictation;
mod gateway;
mod instance;
mod lang;
mod local_setup;
mod model_download;
#[cfg(test)]
mod ui_checks;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use dictation::DictationState;
use whispr_core::AppConfig;

#[tauri::command]
fn get_config() -> AppConfig {
    AppConfig::load()
}

#[tauri::command]
fn list_microphones() -> Result<Vec<String>, String> {
    whispr_core::audio::AudioCapture::input_devices().map_err(|e| e.to_string())
}

#[tauri::command]
fn save_config(app: AppHandle, config: AppConfig) -> Result<(), String> {
    let previous = AppConfig::load();
    config.save().map_err(|e| e.to_string())?;
    if previous.hotkey != config.hotkey || previous.copy_latest_hotkey != config.copy_latest_hotkey
    {
        app.global_shortcut()
            .unregister_all()
            .map_err(|e| e.to_string())?;
        register_hotkeys(&app, &config)?;
    }
    if previous.show_hud && !config.show_hud {
        dictation::hide_hud(&app);
    }
    let gateway_changed = gateway::settings_changed(&previous, &config);
    if previous.ui_language != config.ui_language {
        lang::apply_tray_language(&app, &config.ui_language);
    }
    if gateway_changed {
        gateway::restart(&app);
    }
    Ok(())
}

#[tauri::command]
fn toggle_dictation(app: AppHandle) -> Result<bool, String> {
    dictation::toggle(&app)
}

#[tauri::command]
fn start_gateway(app: AppHandle) {
    gateway::restart(&app);
}

#[tauri::command]
fn restart_gateway(app: AppHandle) {
    gateway::restart(&app);
}

#[tauri::command]
fn stop_gateway(app: AppHandle) -> Result<(), String> {
    if gateway::shutdown(&app) {
        gateway::emit_stopped(&app);
        Ok(())
    } else {
        Err("No app-managed gateway is running. External gateways are never stopped.".into())
    }
}

/// Setup-guide data. When no gateway is available any other way, this also
/// unpacks the gateway sources embedded in the executable so the guide's
/// commands have a folder to run in.
#[tauri::command]
async fn local_setup_info(app: AppHandle) -> Result<local_setup::LocalSetupInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let gateway = gateway::describe_launch(&app);
        if gateway.is_none() {
            if let Some(dir) = local_setup::user_gateway_dir() {
                local_setup::unpack_sources(&dir)
                    .map_err(|e| format!("could not write {}: {e}", dir.display()))?;
            }
        }
        Ok(local_setup::info(gateway))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Opens one of the guide's fixed pages (releases, Python, NVIDIA drivers).
#[tauri::command]
fn open_link(key: String) -> Result<(), String> {
    local_setup::open_link(&key)
}

/// True when `latest` (a release tag) is newer than this build.
#[tauri::command]
fn is_newer_version(latest: String) -> bool {
    local_setup::is_newer(&latest, local_setup::VERSION)
}

#[tauri::command]
fn hide_hud(app: AppHandle) {
    dictation::hide_hud(&app);
}

/// Settings-page helper: waits so the user can focus a target field, then
/// inserts sample text through the real insertion path.
#[tauri::command]
async fn test_insert(app: AppHandle, text: String, method: String) -> Result<String, String> {
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    dictation::insert_text(&app, text, whispr_insert::InsertMethod::parse(&method))
        .await
        .map(|via| format!("{via:?}"))
}

fn register_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let shortcut: Shortcut = hotkey
        .parse()
        .map_err(|e| format!("invalid hotkey {hotkey:?}: {e}"))?;
    app.global_shortcut()
        .register(shortcut)
        .map_err(|e| format!("failed to register hotkey {hotkey:?}: {e}"))
}

fn register_hotkeys(app: &AppHandle, config: &AppConfig) -> Result<(), String> {
    register_hotkey(app, &config.hotkey)?;
    if !config.copy_latest_hotkey.is_empty() && config.copy_latest_hotkey != config.hotkey {
        register_hotkey(app, &config.copy_latest_hotkey)?;
    }
    Ok(())
}

/// True when the fired shortcut is the copy-latest one (dictation toggle wins
/// if both are configured to the same chord).
fn is_copy_latest_shortcut(shortcut: &Shortcut, config: &AppConfig) -> bool {
    config.hotkey.parse::<Shortcut>().ok().as_ref() != Some(shortcut)
        && config.copy_latest_hotkey.parse::<Shortcut>().ok().as_ref() == Some(shortcut)
}

/// Bring the settings window to the front (tray menu, second app start).
fn show_settings(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn main() {
    instance::wait_for_replaced_instance();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    tauri::Builder::default()
        // Must be the first plugin. One app and one gateway at a time: two
        // instances would fight over the hotkeys, and the second one could
        // not restart the first one's gateway, so model changes made in it
        // would never apply. A new start replaces the running instance.
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            instance::replaced_by(app, &args, &cwd);
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        let copy = is_copy_latest_shortcut(shortcut, &AppConfig::load());
                        // Capture start and clipboard access can block briefly;
                        // keep them off the input-event thread.
                        let app = app.clone();
                        std::thread::spawn(move || {
                            if copy {
                                dictation::copy_latest(&app);
                            } else {
                                let _ = dictation::toggle(&app);
                            }
                        });
                    }
                })
                .build(),
        )
        .manage(DictationState::default())
        .manage(dictation::LatestTranscript::default())
        .manage(gateway::GatewayState::default())
        .invoke_handler(tauri::generate_handler![
            get_config,
            list_microphones,
            save_config,
            toggle_dictation,
            start_gateway,
            restart_gateway,
            stop_gateway,
            hide_hud,
            test_insert,
            local_setup_info,
            open_link,
            is_newer_version
        ])
        .setup(|app| {
            let handle = app.handle();

            let settings =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("Whispr")
                    // Sidebar + one page of cards. Keep the initial window
                    // inside a 768 px-tall Windows work area (title bar +
                    // taskbar included); pages scroll instead of growing.
                    // Below 700 px wide the sidebar turns into a tab strip.
                    .inner_size(920.0, 660.0)
                    .min_inner_size(520.0, 520.0)
                    .center()
                    .visible(true)
                    .build()?;

            // Closing Settings only hides the window. The tray app and managed
            // gateway keep running so model downloads and dictation continue.
            let settings_handle = settings.clone();
            settings.on_window_event(move |event| {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = settings_handle.hide();
                }
            });

            WebviewWindowBuilder::new(app, "hud", WebviewUrl::App("hud.html".into()))
                .title("Whispr HUD")
                .inner_size(560.0, 104.0)
                .resizable(false)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .focused(false)
                .visible(false)
                .build()?;

            let cfg = AppConfig::load();
            let text = lang::tray_text(&cfg.ui_language);
            let toggle_item = MenuItem::with_id(app, "toggle", text.toggle, true, None::<&str>)?;
            let settings_item =
                MenuItem::with_id(app, "settings", text.settings, true, None::<&str>)?;
            let copy_latest_item =
                MenuItem::with_id(app, "copy-latest", text.copy_latest, true, None::<&str>)?;
            let gateway_item = MenuItem::with_id(
                app,
                "restart-gateway",
                text.restart_gateway,
                true,
                None::<&str>,
            )?;
            let quit_item = MenuItem::with_id(app, "quit", text.quit, true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &settings_item,
                    &toggle_item,
                    &copy_latest_item,
                    &gateway_item,
                    &quit_item,
                ],
            )?;

            TrayIconBuilder::with_id("whispr-tray")
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .tooltip(text.tooltip_idle)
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
                    "settings" => show_settings(app),
                    "restart-gateway" => gateway::restart(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            // Keep the items so their labels can follow a language change.
            app.manage(lang::TrayMenu {
                toggle: toggle_item,
                settings: settings_item,
                copy_latest: copy_latest_item,
                restart_gateway: gateway_item,
                quit: quit_item,
            });

            let cfg = AppConfig::load();
            if let Err(e) = register_hotkeys(handle, &cfg) {
                tracing::warn!("{e}");
            }

            // Bring up the local gateway with the app (no manual Python).
            gateway::ensure(handle);

            // Terminal/systemd kills should still stop the managed gateway:
            // route SIGINT/SIGTERM through the normal exit path.
            #[cfg(unix)]
            {
                let handle = handle.clone();
                tauri::async_runtime::spawn(async move {
                    use tokio::signal::unix::{signal, SignalKind};
                    let (Ok(mut term), Ok(mut int)) = (
                        signal(SignalKind::terminate()),
                        signal(SignalKind::interrupt()),
                    ) else {
                        return;
                    };
                    tokio::select! {
                        _ = term.recv() => {}
                        _ = int.recv() => {}
                    }
                    handle.exit(0);
                });
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to run Whispr")
        .run(|app, event| {
            // Fires for tray Quit, app.exit() and (via the signal task) SIGTERM.
            if let RunEvent::Exit = event {
                gateway::shutdown(app);
            }
        });
}
