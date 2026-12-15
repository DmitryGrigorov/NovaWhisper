# NovaWhisper

<div align="center">

**Speak naturally. Keep your flow.**

**English** · [Русский](README.ru.md)

</div>

## Whisper for local use

NovaWhisper is a build of Whisper meant to run **on your own computer**. Out
of the box, speech is recognized by a local Whisper model (faster-whisper on
Windows and Linux, MLX on Apple Silicon): your voice and your transcripts stay
on the machine, there is no account or subscription, and dictation keeps
working without an internet connection.

What that asks of the computer:

- **Nothing to install** with the ready-to-run package
  `NovaWhisper-<version>-windows.zip`: it carries the speech engine, so no
  Python, Node.js or AI tools are needed. Unpack, start, wait for the model —
  step by step in [docs/USAGE.md](docs/USAGE.md#quick-start-without-installing-anything).
- **An NVIDIA graphics card** is recommended on Windows: `large-v3` runs
  faster than real time on an RTX 3060 (12 GB). Without one, use CPU mode
  with the `small` model.
- **Disk space**: about 1–2 GB for the package, plus the model —
  `large-v3` ≈ 3 GB, `large-v3-turbo` ≈ 1.6 GB, `small` ≈ 0.5 GB.
- The small `NovaWhisper-<version>.exe` (10 MB) has no engine inside and needs
  **Python 3.11 or newer**; the app's *Local models* page gives the exact
  install commands.

The app goes online only for these, and nothing else:

| When | Where | Why |
|---|---|---|
| First start of a model | Hugging Face | One-time download of the Whisper model |
| A minute after start, then every 6 hours | GitHub | Checks whether a newer release exists; downloads nothing |
| Only if you turn it on | Deepgram | Cloud recognition — when the provider is **Deepgram**, or it is **Auto** and `DEEPGRAM_API_KEY` is set |
| Only if you turn it on | Anthropic | **Full polish (AI)** with `ANTHROPIC_API_KEY` set; the default polish is rule-based and local |

To be certain nothing leaves the machine, set the provider to **Local Whisper**
and keep AI polish on **Remove fillers** or **Off**.

## What it can do

- Dictate into any program: press a global hotkey, speak, press it again —
  the text is inserted at the cursor.
- Recognize about a hundred languages locally, with auto-detection.
- Clean up the transcript: filler words, repeated words, capitalization,
  final punctuation.
- Keep your spelling of names and terms with a personal dictionary, and
  expand spoken snippets into longer text.
- Keep the last 20 transcripts in the Voice clipboard, and copy the latest
  one with its own hotkey.
- Show an optional recording overlay with the live text.
- Work from the tray and manage its own speech server.
- Walk you through installing the packages and models it needs, and tell you
  when a new version is out.

**How to use it: [docs/USAGE.md](docs/USAGE.md)** — first start, the packages
and models that get installed, everyday dictation, settings, troubleshooting.

## Why this project

Typing breaks your train of thought. NovaWhisper lets you dictate instead:
press a global hotkey, speak in any application, and a polished transcript is
inserted exactly where your cursor is — no copy-pasting between a separate
dictation app and the one you're actually using.

It's built to keep dictation private and flexible rather than locking you
into one cloud vendor: speech recognition can run fully offline with a local
Whisper model, or use Deepgram when you want cloud-quality recognition. A
polish step cleans up filler words and stutters before the text lands in your
editor.

Supported today: Windows 11 (primary target, with NVIDIA CUDA acceleration),
macOS on Apple Silicon, and Linux (X11/XWayland).

## See it in action

![NovaWhisper home page](assets/home.png)

| | |
|---|---|
| ![Model download progress](assets/download.png) The first start downloads the model and shows what is left | ![Recording](assets/recording.png) Press the hotkey in any app and speak |
| ![Recording overlay while listening](assets/hud-listening.png) Optional overlay with the live text | ![Recording overlay with the result](assets/hud-done.png) The text is inserted at the cursor |
| ![Dictation settings](assets/dictation.png) Hotkeys, microphone, overlay | ![Text settings](assets/text.png) Language, cleanup, insertion, dictionary |
| ![Speech engine settings](assets/engine.png) Model and device | ![Tray menu](assets/tray.png) Start, stop and switch the model from the tray |

<details>
<summary>Inserting text into another program (animation)</summary>

![NovaWhisper inserting dictated text at the cursor](assets/ScreenCapture.gif)

</details>

## How it works

NovaWhisper runs as two processes:

1. The Rust/Tauri **desktop app** captures the microphone, shows the HUD, and
   inserts text into the focused application.
2. The Python/FastAPI **gateway** runs speech recognition (mock / local
   Whisper / Deepgram) and polishes the transcript.

You never manage the gateway yourself: the desktop app starts it on launch
and stops it on quit, using the bundled `whispr-gateway` sidecar in packaged
builds or `server/gateway/.venv` in source builds. A gateway you started
manually is detected and left running. See
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the full design.

The user flow is **configure and save → start and speak → stop and recognize
automatically → receive and use the text**, with every recognized transcript
also kept in the in-app Voice clipboard.

## Quick start (from source)

```sh
# 1. Gateway (Python)
cd server/gateway
python3 -m venv .venv   # py -m venv .venv on Windows
./.venv/bin/pip install -r requirements.txt          # mock/dev providers
./.venv/bin/pip install -r requirements-local.txt    # + local Whisper (optional)

# 2. Desktop app (Rust) — from the repository root; starts/stops the gateway itself
cargo run -p whispr-desktop
```

Then in Settings: pick a microphone, language, STT provider, and hotkey, save,
and wait for the gateway status to turn ready.

No build tools? On Windows, download the portable `NovaWhisper-<version>.exe`
from the [releases page](https://github.com/DmitryGrigorov/NovaWhisper/releases);
its **Local models** page walks you through Python and the model setup.

This covers the common case only. For a clean-machine Windows/CUDA walkthrough,
macOS Apple Silicon setup, Linux system packages, self-contained installers,
and troubleshooting, see **[docs/INSTALL.md](docs/INSTALL.md)**.

## Verification

```sh
cargo test --workspace
cd server/gateway && ./.venv/bin/python -m pytest
```

## Repository map

| Path | Purpose |
|---|---|
| `core/` | Rust audio, protocol, VAD, configuration, and streaming client |
| `platform/insert/` | Cross-application text insertion |
| `apps/desktop/` | Tauri desktop app and UI |
| `server/gateway/` | FastAPI gateway, STT providers, and transcript polish |
| `scripts/` | `build-gateway.sh` / `.ps1` — self-contained gateway sidecar builds |
| `shared/protocol.md` | Client/gateway wire protocol |
| `docs/` | Installation, architecture, structure, and development recipes |

## Documentation

- [docs/USAGE.md](docs/USAGE.md) — user guide: what the app does, packages and models, everyday use
- [docs/INSTALL.md](docs/INSTALL.md) — full platform setup, packaging, troubleshooting
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — stack rationale, roadmap, risk register
- [docs/STRUCTURE.md](docs/STRUCTURE.md) — file map, runtime picture, invariants
- [docs/SKILLS.md](docs/SKILLS.md) — task recipes for common changes
