# Project Structure

*Map of the codebase for humans and agents. One line per file: what it is and
when to touch it. See [SKILLS.md](SKILLS.md) for task recipes and
[ARCHITECTURE.md](ARCHITECTURE.md) for the why.*

## Runtime picture

```
Desktop app (Rust/Tauri)                Gateway (Python/FastAPI)
─────────────────────────               ────────────────────────
app start/exit ──► gateway.rs ──spawn/kill──► uvicorn app.main:app
                     (skipped if a gateway already answers /healthz)
hotkey ──► dictation.rs                 /v1/stream (WebSocket)
             │ AudioCapture (cpal)        │ SttSession (mock | whisper_mlx | whisper_local | deepgram)
             │ 16kHz PCM chunks           │   partial_queue ──► "partial" frames
             ▼                            ▼
           stream_utterance ──WS──►     receive audio ──► STT ──► polish()
             │ StreamEvents ◄──WS──     "final" {text, raw_text}
             ▼
           snippets.expand ──► whispr_insert::insert_text ──► focused app
           HUD events (whispr://event) ──► ui/hud.html + ui/index.html
```

## File map

### `core/` — whispr-core (Rust lib, shared by all clients)

| File | What it is | Touch it when |
|---|---|---|
| `src/protocol.rs` | Serde types for the wire protocol (`ClientMessage`, `ServerMessage`; `tag="type"`, snake_case) | Protocol changes — **sync point**, see Invariants |
| `src/audio.rs` | `AudioCapture` (cpal → dedicated thread → 16 kHz mono i16 chunks via tokio mpsc), `LinearResampler`, `LevelProbe` (mic meter), `resample_to_target()` | Capture bugs, resampling, new audio formats (Opus) |
| `src/client.rs` | `stream_utterance()` — one WS connection per utterance; forwards audio, emits `StreamEvent`s; stop via oneshot (dropped sender = "end on audio close") | Protocol changes, reconnect logic, timeouts |
| `src/vad.rs` | Energy VAD with hysteresis/hangover (`Vad::push` → `SpeechStart/End`). **Built + tested but not yet wired into the desktop app** | Implementing auto-stop |
| `src/dictionary.rs` | `SnippetEngine::expand()` — whole-utterance and inline multi-word trigger replacement | Snippet matching rules |
| `src/config.rs` | `AppConfig` (serde, `#[serde(default)]`) persisted at `config_dir()/whispr/config.json` | Adding a setting — **sync point** with settings UI |
| `examples/whispr_cli.rs` | CLI harness: stream a WAV or mic to the gateway, print partials/final. Primary no-GUI E2E tool | Testing pipeline changes |

### `platform/insert/` — whispr-insert (Rust lib)

| File | What it is | Touch it when |
|---|---|---|
| `src/lib.rs` | `insert_text(text, InsertMethod)` — tiered: accessibility → clipboard-paste (arboard + enigo Ctrl/Cmd+V, saves & restores clipboard) → keystroke typing | Insertion behavior, fallback order |
| `src/accessibility.rs` | Per-OS tier-1 stubs (`cfg(target_os)`); all currently return `Err` → falls through to paste | Implementing native AX (macOS) / UIA (Windows) / AT-SPI (Linux) |

### `apps/desktop/` — whispr-desktop (Tauri 2)

| File | What it is | Touch it when |
|---|---|---|
| `src-tauri/src/main.rs` | Tauri builder: tray menu (incl. Restart Gateway), global-shortcut plugin + registration, window creation (settings `main`, HUD `hud`), commands `get_config`/`save_config`/`toggle_dictation`/`test_insert`, SIGTERM/SIGINT → clean exit, `RunEvent::Exit` → gateway shutdown | New commands, windows, tray items |
| `src-tauri/src/dictation.rs` | Session state machine: `toggle()` start/stop, capture → stream → events → snippet expand → insert; HUD show/hide/position; emits `whispr://event` | Dictation flow, event payloads — **sync point** with UI |
| `src-tauri/src/gateway.rs` | Managed-gateway supervisor: health-check, discovery (`WHISPR_GATEWAY_BIN` → bundled `whispr-gateway` sidecar → repo `.venv` → PATH python → per-user `config_dir/whispr/gateway` once it has a `.venv`), spawn with `WHISPR_*` env from config, log to `config_dir/whispr/gateway.log`, kill process tree on exit/restart. Never kills an externally started gateway | Gateway lifecycle, discovery order, sidecar layout |
| `src-tauri/src/local_setup.rs` | Single-file release support: unpacks the gateway sources embedded by `build.rs` into `config_dir/whispr/gateway`, probes Python / `nvidia-smi`, builds the setup commands for the in-app guide (`local_setup_info`), opens the fixed guide links (`open_link`), compares release versions (`is_newer_version`) | Local-models guide data, embedded-gateway layout, update check |
| `src-tauri/build.rs` | `tauri_build` + embeds `server/gateway` sources (`app/**/*.py`, `requirements*.txt`, `run_gateway.py`) and a content fingerprint into the executable | Gateway files that must ship inside the exe |
| `src-tauri/src/model_download.rs` | `DownloadWatch`: bytes of the model being downloaded (the `*.incomplete` file and finished files in the Hugging Face hub cache) and its full size (the `trees/<revision>.json` listing), polled while the gateway starts | Download progress |
| `src-tauri/src/instance.rs` | One app, one gateway: starting the app again makes the running instance stop its gateway, start the new executable and quit (`tauri-plugin-single-instance` + `WHISPR_REPLACES_PID`) | Start/handover behaviour |
| `src-tauri/src/ui_checks.rs` | Tests only: every `AppConfig` field has an input id in `index.html`; every `tr("…")` text in `index.html`/`hud.html` has a Russian translation | A new config field or UI text fails here first |
| `src-tauri/src/lang.rs` | Tray texts in English and Russian (`tray_text`) | Tray texts; adding a language |
| `src-tauri/src/tray.rs` | Tray icon and menu: left click opens the window; start/stop dictation and copy-latest (labels show the hotkeys and follow the recording state), Model and Dictation Language submenus that save through `apply_config` and emit `config`, open, restart server, quit. `refresh` redraws labels and check marks from the saved config | Tray menu items and behaviour |
| `src-tauri/tauri.conf.json` | App config: `frontendDist: "../ui"`, `withGlobalTauri: true`, bundle icons + `resources: ["gateway/**/*"]` (sidecar staging); per-OS targets in `tauri.windows.conf.json` (nsis) / `tauri.macos.conf.json` (dmg) | Windows/bundle/config changes |
| `src-tauri/gateway/` | Staging dir for the PyInstaller gateway sidecar (built by `scripts/build-gateway.*`, gitignored except README.txt) | Packaging changes |
| `src-tauri/capabilities/default.json` | IPC permissions for windows `main` + `hud` (`core:default`) | Adding a window (add its label here) or JS plugin APIs |
| `src-tauri/icons/` | App icon (microphone on a gradient tile): PNGs for the bundle and a multi-size `icon.ico` for the Windows exe, all generated by `make_icons.py` (Pillow) and checked in | Rebranding — edit the script, run it, rebuild |
| `ui/index.html` | Settings window (vanilla JS, `window.__TAURI__`): sidebar navigation + one page of cards per section (Home, Local models guide, Dictation, Text, Speech engine, System); loads/saves `AppConfig`, event log, RU/EN interface switch (English strings in the markup are the keys of the `RU` dictionary, `tr()` for texts set from script, `data-dyn` on elements script fills in; the choice is saved to `AppConfig.ui_language` at once), local-models guide, update notice (asks the GitHub releases API — the only outbound request the UI makes) | New settings — field ids mirror `AppConfig` keys; put the row on the page it belongs to |
| `ui/hud.html` | Recording overlay: live partial text, pulsing dot, mic level bar; listens to `whispr://event` | HUD look/behavior |

### `server/gateway/` — Python FastAPI

| File | What it is | Touch it when |
|---|---|---|
| `app/parent_watch.py` | Exits the gateway when the app that started it (`WHISPR_PARENT_PID`) is gone, so a killed app never leaves a gateway that the next start would treat as external. A gateway started by hand is unaffected | Gateway lifetime |
| `app/main.py` | WS `/v1/stream` endpoint (start → audio frames → stop → final), `/healthz`, lifespan preloads local Whisper | Protocol changes — **sync point** |
| `app/providers/base.py` | `SttSession` ABC: `start()/feed()/finish()` + `partial_queue` (`None` = end sentinel) | Provider interface changes |
| `app/providers/mock.py` | Offline provider: reveals canned transcript ~2.5 words/sec of audio (`WHISPR_MOCK_TRANSCRIPT`) | Test/dev behavior |
| `app/providers/whisper_local.py` | faster-whisper on local GPU/CPU (default model `large-v3`); 1 s incremental partial decodes (beam 1), final beam 5; module-level model cache | Local STT tuning |
| `app/providers/whisper_mlx.py` | MLX Whisper on Apple Silicon GPU/Metal; shared process model cache, serialized unified-memory inference, live partials | macOS GPU STT tuning |
| `app/providers/deepgram.py` | Deepgram streaming WS client (untested against live API — no key in dev) | Cloud STT |
| `app/providers/__init__.py` | `resolve_provider_name()` (env override → deepgram-if-key → whisper-if-installed → mock) + `create_session()` | Registering a provider |
| `app/polish.py` | `apply_rules()` (fillers, stutters, casing, punctuation, dictionary casing) and `llm_polish()` (Claude `claude-haiku-4-5`, prompt-cached system block, falls back to rules on any failure) | Polish behavior, prompts |
| `run_gateway.py` | Console/frozen entry point (`--host/--port`); what the PyInstaller sidecar executes | Sidecar CLI changes |
| `tests/` | `test_polish.py` (rules), `test_providers.py` (selection), `test_stream.py` (WS end-to-end with mock) | Any gateway change — keep green |
| `requirements.txt` / `requirements-faster.txt` / `requirements-mlx.txt` / `requirements-local.txt` | Base deps / CPU faster-whisper / Apple MLX / Windows CUDA | Dependency changes |

### Other

| Path | What it is |
|---|---|
| `shared/protocol.md` | **Normative** wire-protocol spec — update first, then the two implementations |
| `scripts/release.ps1` | Portable Windows release: test, build, copy the exe to `release/NovaWhisper-<version>.exe` (gitignored); `-Publish` creates the GitHub release `v<version>` |
| `scripts/build-gateway.sh` / `.ps1` | Build the self-contained gateway sidecar (PyInstaller onedir) into `apps/desktop/src-tauri/gateway/` for bundling |
| `docs/ARCHITECTURE.md` | Founding plan: stack decisions, P0–P2 roadmap, risk register (R-1…R-8) |
| `docs/SKILLS.md` | Task recipes for common changes |
| `Cargo.toml` (root) | Workspace: `core`, `platform/insert`, `apps/desktop/src-tauri` |

## Invariants & sync points

1. **Wire protocol lives in three places** and must stay in sync:
   `shared/protocol.md` (spec) ⇄ `core/src/protocol.rs` ⇄
   `server/gateway/app/main.py` (+ `tests/test_stream.py`). Audio is raw PCM
   s16le, 16 kHz, mono, binary WS frames; control messages are JSON text
   frames tagged by `"type"`.
2. **Desktop event contract**: Rust emits Tauri event `whispr://event` with
   `kind` ∈ `status{recording} | ready | partial{text} | final{text,raw_text,duration_ms} | inserted{via} | copied{text} | error{message} | level{value} | gateway{state,message}`; `config` (no fields) after the tray menu changed a setting, so the settings window re-reads it; while a model downloads, `gateway{state:"starting",downloaded_bytes,total_bytes|null}` arrives about once a second without a message.
   Consumers: `ui/hud.html`, `ui/index.html`. Change in `dictation.rs` or
   `gateway.rs` → update both pages (unknown kinds are ignored by the HUD).
3. **Config field names**: `AppConfig` serde keys == element ids in
   `ui/index.html` (`gateway_url`, `hotkey`, `copy_latest_hotkey`, `language`, `polish_mode`,
   `insert_method`, `manage_gateway`, `stt_provider`, `whisper_model`,
   `whisper_device`, `whisper_compute`, `ui_language`, `dictionary`, `snippets`). New fields
   need `#[serde(default)]`-compatible defaults so old config files keep loading.
4. **Provider contract**: exactly one `None` pushed to `partial_queue` when
   the session ends (the gateway's forwarder task blocks on it).
5. **cpal `Stream` is `!Send`** — it must stay on the dedicated capture
   thread (`audio.rs`); never move it into async code.
6. **Version lives in one place**: `[workspace.package] version` in the root
   `Cargo.toml`. `tauri.conf.json` has no `version` on purpose (Tauri falls
   back to Cargo's); release tags are `v<version>` and the in-app update
   notice compares against it.
7. **New Tauri windows** must be added to `capabilities/default.json`
   `windows` list or their JS gets no IPC.

## Known gaps (deliberate, on the roadmap)

- `accessibility.rs` tiers are stubs → paste tier does all insertion.
- VAD exists but auto-stop isn't wired (`auto_stop` config flag is read but unused).
- Audio is uncompressed PCM (Opus planned).
- Deepgram provider and `llm_polish` are implemented but not exercised against
  live APIs in CI.
- PyInstaller sidecar builds (`scripts/build-gateway.*`) are per-OS and not
  exercised in CI; the venv/dev discovery path is what tests cover.
- Linux Wayland: global hotkey and enigo-paste need X11/XWayland (see R-3 in
  ARCHITECTURE.md).
- No mobile apps, no sync service yet (P1/P2).
