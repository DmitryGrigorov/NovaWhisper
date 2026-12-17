#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod dictation;
mod gateway;
mod instance;
mod lang;
mod local_setup;
mod model_download;
mod tray;
#[cfg(test)]
mod ui_checks;

use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use dictation::DictationState;
use whispr_core::AppConfig;

#[tauri::command]
fn copy_transcript(text: String) -> Result<(), String> {
    whispr_insert::copy_to_clipboard(&text).map_err(|e| e.to_string())
}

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
    apply_config(&app, config)
}

/// Save the config and make the running app follow it: hotkeys, HUD, tray
/// menu and, when an engine setting changed, a gateway restart. Used by the
/// settings window and by the tray menu.
pub(crate) fn apply_config(app: &AppHandle, config: AppConfig) -> Result<(), String> {
    let previous = AppConfig::load();
    let manager = app.global_shortcut();
    let old: Vec<_> = hotkeys(&previous)
        .filter_map(|key| key.parse::<Shortcut>().ok())
        .filter(|s| manager.is_registered(*s))
        .collect();
    change_hotkeys(
        &old,
        &config,
        |s, enable| {
            let result = if enable {
                manager.register(s)
            } else {
                manager.unregister(s)
            };
            result.map_err(|e| format!("Cannot change shortcut {s}: {e}"))
        },
        || config.save().map_err(|e| e.to_string()),
    )?;
    if previous.show_hud && !config.show_hud {
        dictation::hide_hud(app);
    }
    let gateway_changed = gateway::settings_changed(&previous, &config);
    tray::refresh(app);
    if gateway_changed {
        gateway::restart(app);
    }
    Ok(())
}

#[tauri::command]
fn toggle_dictation(app: AppHandle) -> Result<bool, String> {
    dictation::toggle(&app)
}

#[tauri::command]
fn start_gateway(app: AppHandle) {
    gateway::ensure(&app);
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
    dictation::insert_text(
        &app,
        text,
        whispr_insert::InsertMethod::parse(&method),
        None,
    )
    .await
    .map(|via| format!("{via:?}"))
}

fn hotkeys(cfg: &AppConfig) -> impl Iterator<Item = &str> {
    [cfg.hotkey.as_str(), cfg.copy_latest_hotkey.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
}

// Reserve new keys before releasing the old ones. Swaps reuse existing registrations.
fn change_hotkeys(
    old: &[Shortcut],
    cfg: &AppConfig,
    mut set: impl FnMut(Shortcut, bool) -> Result<(), String>,
    save: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let new = hotkeys(cfg)
        .map(|key| {
            key.parse::<Shortcut>()
                .map_err(|e| format!("Invalid shortcut {key}: {e}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if new.len() == 2 && new[0] == new[1] {
        return Err("Use different shortcuts for dictation and copying.".into());
    }
    let mut undo = Vec::new();
    let result = (|| {
        for (from, to, enable) in [(&new[..], old, true), (old, &new[..], false)] {
            for &key in from {
                if !to.contains(&key) {
                    set(key, enable)?;
                    undo.push((key, !enable));
                }
            }
        }
        save()
    })();
    if result.is_err() {
        for (key, enable) in undo.into_iter().rev() {
            if let Err(e) = set(key, enable) {
                tracing::warn!("Shortcut rollback failed: {e}");
            }
        }
    }
    result
}

/// True when the fired shortcut is the copy-latest one (dictation toggle wins
/// if both are configured to the same chord).
fn is_copy_latest_shortcut(shortcut: &Shortcut, config: &AppConfig) -> bool {
    config.hotkey.parse::<Shortcut>().ok().as_ref() != Some(shortcut)
        && config.copy_latest_hotkey.parse::<Shortcut>().ok().as_ref() == Some(shortcut)
}

/// Bring the settings window to the front (tray menu, second app start).
pub(crate) fn show_settings(app: &AppHandle) {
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
        .manage(gateway::GatewayState::default())
        .invoke_handler(tauri::generate_handler![
            get_config,
            copy_transcript,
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

            tray::build(app)?;

            let cfg = AppConfig::load();
            for key in hotkeys(&cfg) {
                if let Err(e) = handle.global_shortcut().register(key) {
                    tracing::warn!("Cannot register {key}: {e}");
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflict_and_failed_save_restore_previous_shortcuts() {
        let cfg = AppConfig::default();
        let old = ["ctrl+f8".parse::<Shortcut>().unwrap()];
        for conflict in [true, false] {
            let mut active = old.to_vec();
            let mut saved = false;
            let result = change_hotkeys(
                &old,
                &cfg,
                |key, enable| {
                    if conflict && key == cfg.copy_latest_hotkey.parse::<Shortcut>().unwrap() {
                        return Err("busy".into());
                    }
                    if enable {
                        active.push(key)
                    } else {
                        active.retain(|s| *s != key)
                    }
                    Ok(())
                },
                || {
                    saved = true;
                    Err("disk full".into())
                },
            );
            assert!(result.is_err());
            assert_eq!(saved, !conflict);
            assert_eq!(active, old);
        }
    }

    #[test]
    fn duplicate_or_invalid_keys_never_change_registrations() {
        for key in ["ctrl+shift+space", "bad-key"] {
            let cfg = AppConfig {
                copy_latest_hotkey: key.into(),
                ..Default::default()
            };
            assert!(change_hotkeys(&[], &cfg, |_, _| panic!(), || panic!()).is_err());
        }
    }
}
