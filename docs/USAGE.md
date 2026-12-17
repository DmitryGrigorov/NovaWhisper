# Using NovaWhisper

**English** · [Русский](USAGE.ru.md)

How to set the app up, dictate with it, and what it installs on your computer.
Build and packaging details are in [INSTALL.md](INSTALL.md).

## What the app can do

- **Dictate into any program.** Press a global hotkey, speak, press it again —
  the text appears where your cursor is: editor, browser, messenger, terminal.
- **Recognize speech on your own computer** with a local Whisper model. About
  a hundred languages, including Russian and English, with auto-detection.
- **Clean up the transcript**: remove "um / uh", collapse repeated words, fix
  spacing, capitalization and the final punctuation mark.
- **Keep your spelling.** A personal dictionary fixes the casing of names and
  terms (`PostgreSQL`, not `postgresql`).
- **Expand snippets.** Say a short trigger, get a long text — a signature, an
  address, a link.
- **Remember recent dictations.** The Voice clipboard keeps the last 20
  transcripts; any of them can be copied again.
- **Show a recording overlay** with the live text, a Stop button and a
  Copy button. Optional and draggable.
- **Live in the tray.** The tray icon shows the state — a red dot while
  recording, an amber one while the text is being recognized — and its menu
  starts dictation, copies the latest transcript and restarts the server.
- **Look after its own speech server.** It starts the server on launch, stops
  it on exit and restarts it when you change the model.
- **Tell you about new versions** without downloading anything by itself.

## Which file to download

Each [release](https://github.com/DmitryGrigorov/NovaWhisper/releases/latest)
has two Windows downloads:

| File | Size | Inside | For whom |
|---|---|---|---|
| `NovaWhisper-<version>-windows.zip` | about 1–2 GB | The app **and** the speech engine with NVIDIA support | Everyone who just wants to dictate. Nothing else to install: no Python, no Node.js, no AI tools |
| `NovaWhisper-<version>.exe` | about 10 MB | The app only | People who already have Python and want to manage the engine themselves — see [The small download](#the-small-download-install-the-engine-yourself) |

## Quick start without installing anything

![Home page](../assets/home.png)

1. **Download** `NovaWhisper-<version>-windows.zip` from the
   [latest release](https://github.com/DmitryGrigorov/NovaWhisper/releases/latest).
2. **Unpack** it to a folder of your own, for example `Documents\NovaWhisper`.
   Keep `NovaWhisper.exe` and the `whispr-gateway` folder next to each other —
   the app finds its engine there.
3. **Start** `NovaWhisper.exe`. The build is not signed, so Windows may warn
   the first time: **More info → Run anyway**.
4. **Wait for the model.** On the first start the app downloads the speech
   model from the internet once (Large v3 ≈ 3 GB by default). The window shows
   how much is downloaded and how much is left; keep the app open.

   ![Model download progress](../assets/download.png)

5. When the top right corner says **Ready**, click into any text field —
   a document, a browser, a chat — press **Ctrl+Shift+Space**, speak, and press
   **Ctrl+Shift+Space** again. The text appears at the cursor.

   ![Recording](../assets/recording.png)

That is all. After the first start the app works without the internet.

**No NVIDIA graphics card?** The same package works on the processor, only
slower. Open **Speech engine** and set Device **CPU**, Compute type **int8**,
Model **Small**, then press **Save Changes**. The **Local models** page has a
button that fills these in.

![Local models page in the ready-to-run package](../assets/local-models.png)

**Disk space**: about 1–2 GB for the unpacked package plus the model
(Small ≈ 0.5 GB, Large v3 Turbo ≈ 1.6 GB, Large v3 ≈ 3 GB).

**Updating**: unpack the new zip over the old folder (or into a new one).
Settings, transcripts and downloaded models are kept.

## The small download: install the engine yourself

This part is only for `NovaWhisper-<version>.exe`, the 10 MB file without
the engine. With the zip package above you can skip it.

### What it needs

This program file is small (about 10 MB) and contains neither Python
nor the speech models. Before the first dictation the computer needs three
things, installed once. The **Local models** page in the app checks each of
them and shows what is still missing.

#### 1. Python

Install [Python 3.11 or newer](https://www.python.org/downloads/). On Windows
tick **Add python.exe to PATH** in the installer.

#### 2. The speech engine (Python packages)

The app unpacks its engine to `%APPDATA%\whispr\gateway` and shows the
commands to run in PowerShell — copy them from the **Local models** page. They
create an isolated environment (`.venv`) in that folder and install packages
into it; nothing is installed system-wide.

| Set | What is installed | Size | Needed for |
|---|---|---|---|
| Base (`requirements.txt`) | `fastapi`, `uvicorn`, `websockets`, `httpx`, `anthropic`, `pytest` | tens of MB | The speech server itself |
| Whisper (`requirements-faster.txt`) | `faster-whisper` with `ctranslate2`, `huggingface-hub`, `tokenizers`, `onnxruntime`, `av` | a few hundred MB | Recognition on the CPU |
| NVIDIA libraries (`requirements-local.txt`) | the Whisper set plus `nvidia-cublas-cu12` and `nvidia-cudnn-cu12` | about 2–3 GB in total | Recognition on an NVIDIA card |

Choose **GPU** on the guide page if you have an NVIDIA card with a current
driver (a separate CUDA Toolkit is not needed), otherwise **CPU**. On Apple
Silicon the guide installs `mlx-whisper` instead.

#### 3. The Whisper model

The model is downloaded automatically from Hugging Face the first time the
server starts with it, and is reused afterwards. Keep the app open until the
indicator in the top right corner says **Ready**.

| Model | Download | Use it when |
|---|---|---|
| Large v3 | ≈ 3 GB | You want the best accuracy and have an NVIDIA card with 6+ GB of memory |
| Large v3 Turbo | ≈ 1.6 GB | You want speed with almost the same quality |
| Small | ≈ 0.5 GB | CPU mode or a card with little memory |

Models are stored in `%USERPROFILE%\.cache\huggingface\hub`, one
`models--…` folder per model. Switching the model in **Speech engine**
downloads the new one; the old one stays until you delete its folder.

If the automatic download stalls, download the model by hand from the engine
folder:

```powershell
cd "$env:APPDATA\whispr\gateway"
$env:HF_HUB_DISABLE_XET = "1"
.\.venv\Scripts\python.exe -c "from faster_whisper import download_model; print(download_model('large-v3'))"
```

#### 4. Settings and start

On the **Local models** page press **Fill in these settings**, then **Save
Changes**, then **Start server**. Recommended values:

| | NVIDIA card | CPU only |
|---|---|---|
| Provider | Local Whisper | Local Whisper |
| Device | CUDA | CPU |
| Compute type | float16 | int8 |
| Model | Large v3 Turbo or Large v3 | Small |

## Everyday use

![Recording overlay](../assets/hud-listening.png)

1. Start NovaWhisper. It sits in the tray; the window can be closed.
2. Click into any text field.
3. Press **Ctrl+Shift+Space** and speak.
4. Press **Ctrl+Shift+Space** again. The text is recognized and inserted.

Other ways to do the same: the **Start Dictation** button on the Home page,
*Start/Stop Dictation* in the tray menu, or the Stop button on the recording overlay.

**Ctrl+Alt+C** copies the latest transcript to the clipboard — useful when the
cursor was in the wrong place.

## Settings

| Page | What is there |
|---|---|
| **Home** | Start button, Voice clipboard, event log |
| **Local models** | The setup guide with checks for Python, the graphics card and the engine |
| **Dictation** | Both hotkeys, the microphone, the recording overlay |
| **Text** | Language, cleanup mode, insertion method, dictionary, snippets |
| **Speech engine** | Server controls, provider, model, device |
| **System** | Version and update check |

| Dictation | Text | Speech engine |
|---|---|---|
| ![Dictation page](../assets/dictation.png) | ![Text page](../assets/text.png) | ![Speech engine page](../assets/engine.png) |

**Ctrl+1…6** open the sections and **Ctrl+S** saves. The tray icon opens the window on a left click; its right-click menu starts and stops dictation, copies the latest transcript and switches the model and the dictation language.

The **RU / EN** switch at the bottom of the sidebar changes the language of the window, the recording overlay and the tray menu at once.

Changes apply after **Save Changes**. Changing the model or device restarts
the speech server.

- **Hotkeys.** Click the field and press the combination. Delete or Backspace
  clears it.
- **Language.** Auto-detect works; choosing the language you actually speak is
  more reliable for short phrases.
- **AI polish.** *Off* gives the raw transcript. *Remove fillers* (default)
  cleans it up by rules on your computer. *Full polish (AI)* rewrites the text
  with a cloud model and needs `ANTHROPIC_API_KEY`; without the key it falls
  back to the rules.
- **Insertion.** *Auto* is right for almost every program. *Clipboard paste*
  puts the text in through the clipboard and restores what was there. *Type
  keystrokes* is slower but works where pasting is blocked. **Test insertion**
  tries the chosen method.
- **Personal dictionary.** One term per line, spelled the way you want it.
- **Snippets.** One per line: `spoken trigger :: text`, with `\n` for a line
  break. Example: `my signature :: Best regards,\nDmitry`.

## Updating and removing

- **Update**: unpack the new zip over the old folder, or replace the program
  file with the new one. The engine folder, its packages, the models and your
  settings are kept.
- **Free disk space**: delete unused `models--…` folders from
  `%USERPROFILE%\.cache\huggingface\hub`.
- **Remove everything**: quit the app from the tray, then delete the program
  folder (or file), `%APPDATA%\whispr` (settings, engine, packages, log) and the model
  folders.

## If something does not work

| What you see | What to do |
|---|---|
| "Needs attention" in the top right corner | Open **Local models**: the red or yellow mark shows the missing step |
| The server does not start | Read the last lines of `%APPDATA%\whispr\gateway.log` |
| `cublas64_12.dll` or `cudnn64_9.dll` is missing | Run the GPU commands from **Local models** again, then **Restart server** |
| Recognition is very slow | The model is running on the CPU: set Device to CUDA, or switch to the Small model |
| The text is not inserted | Try **Clipboard paste** or **Type keystrokes** on the Text page; use Ctrl+Alt+C to get the text meanwhile |
| The hotkey does nothing | Another program holds the combination — set a different one on the Dictation page |
| Windows warns on first start | The build is not signed: **More info → Run anyway** |
| The zip package says the engine is missing | `NovaWhisper.exe` was moved away from the `whispr-gateway` folder — keep both in one folder |

More cases are in the Troubleshooting section of [INSTALL.md](INSTALL.md).
