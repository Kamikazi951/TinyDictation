<p align="center"><img src="windows/assets/icon.png" width="112" alt="TinyDictation icon"></p>
<h1 align="center">TinyDictation</h1>
<p align="center">Hold a key, speak, let go. Your words are typed where your cursor is.<br>
Private dictation for Windows in 73 languages, recognized on your own PC. <b>About 2 MB of RAM</b> while it waits.</p>

<p align="center"><img src="docs/screens/1-demo.gif" width="880" alt="The words appear above a small pill as they are spoken, then are typed into a message"></p>

> **Early version.** Tested on one Windows 11 PC so far.

## What it does

- **Live text.** Your words appear while you speak, not after.
- **Types anywhere.** The text goes into the program you are in: a chat, a browser, an editor, a terminal.
- **Fix it before it is typed.** Click the live text to stop and change it. Put the cursor anywhere, press **Speak**, and new words go in there.
- **73 languages, or Auto.** Some come in several kinds, such as 12 of Arabic. Auto listens and picks among the languages you have on your PC.
- **Bars that hear you.** They stay still in silence and turn green with your voice, so you see at once that your microphone works.
- **Leaves your clipboard alone.** Switch on *Copy to clipboard* if you want every text there too.
- **Light, dark, or the same as Windows.**
- **Stream Deck and OpenDeck.** One small plugin for both, with a key that moves with your voice. [How to add it](#a-button-on-a-stream-deck-or-opendeck)
- **Stays out of the way.** It waits beside the clock and can start with Windows.

<p align="center"><img src="docs/screens/2-edit.png" width="880" alt="The live text stopped for a change, with the cursor inside it and a Speak button below"></p>

| Settings | Languages | The kinds of Arabic, in the dark theme |
|---|---|---|
| ![Settings](docs/screens/3-settings.png) | ![The list of languages, with a search and the size of each download](docs/screens/4-languages.png) | ![The kinds of Arabic, from Morocco to Iraq](docs/screens/5-arabic.png) |

The demo is the real program, listening to a computer voice.

## Install

1. Download `TinyDictation-Setup` from [Releases](../../releases/latest) and open it. It installs for your user only and never asks for administrator rights.
2. Windows may say **"Windows protected your PC"**, because the installer has no paid signature yet. If you downloaded it from this page, choose *More info*, then *Run anyway*. You can check the file against `SHA256SUMS.txt` with `Get-FileHash`.
3. TinyDictation opens and asks what you speak. It gets that language once, and is ready.

<p align="center"><img src="docs/screens/6-first.png" width="920" alt="The first start: choose a language, watch it arrive, ready"></p>

Works on 64-bit Windows 11. Windows 10 (2004 or newer) should work but has not been tested.

## How to use it

| Do this | And this happens |
|---|---|
| Hold **Ctrl+Shift+Space**, speak, let go | The text is typed |
| Tap it once, speak, tap again or click **✓** | The same, with your hands free |
| Click the live text | It stops, and you can change it |
| **Enter** or **✓** while you change it | The text is typed where you began |
| **Esc** or **✕** | Nothing is typed |

While you still hold the shortcut, press **Backspace** for that, because Ctrl+Shift+Esc opens Windows' Task Manager. You can choose another shortcut in the settings: open the program, or click its icon beside the clock.

## How light is it?

Measured on 31 December 2026 with version 0.1.0, on a Ryzen 9 5950X with Windows 11, with *Auto* on and a recording in place of the microphone.

| State | RAM | CPU |
|---|---|---|
| Waiting beside the clock | **2.3 MB** | 0 % |
| While you speak | **83 MB** | about half of one core |

RAM is the program's private memory. The program is one file of 1.6 MB, and each language is a download of 30 to 40 MB that takes a little more on disk (English: 38 MB). It needs no graphics card.

## Privacy

- **Your voice never leaves your PC.** It is recognized there, stays in memory, and is never written to disk.
- **No account, no ads, no tracking.** The program goes online for one thing: to download a language when you choose it, from [TinyASR's page on GitHub](https://github.com/dkaraush/tinyasr/tree/main/models). Each file is checked before it is used. GitHub sees your IP address, as with any web page.
- **The microphone is open only while you dictate.**
- **It refuses password fields** when the other program says that a field is one.
- For the shortcut, Windows tells the program only about the keys you chose. It does not read what you type elsewhere.

## A button on a Stream Deck or OpenDeck

One plugin works in both. Hold its key and speak, or tap it once to start and once to end. The key shows a check mark once the text is typed, and `!` when there is something to read on the screen.

1. Download `TinyDictation.streamDeckPlugin` from [Releases](../../releases/latest).
2. **Stream Deck**: open that file. **OpenDeck**: go to *Plugins*, then *Install from file*, and choose it.
3. Drag *Dictate* onto a key.

TinyDictation must be running. The plugin has not been tested on a real Stream Deck yet.

## Good to know

- Recognition makes mistakes, and some languages and accents do better than others. *Auto* is new: if it picks the wrong language, choose yours in the settings.
- If you go to another window before the text is ready, it is not typed there. It waits on the screen for 15 seconds, and a click copies it. After that, right-click the icon beside the clock and choose *Copy last text*.
- Windows does not let a normal program type into one that runs as administrator. There TinyDictation says so and does not listen.
- Settings are in `%APPDATA%\TinyDictation`, languages in `%LOCALAPPDATA%\TinyDictation\models`.
- It uses Segoe UI, or [Thmanyah's font](https://font.thmanyah.com/) if you installed it.
- Windows only for now. Android is planned.

## Build it from source

You need [Rust](https://rustup.rs) and the Visual Studio Build Tools with the C++ workload.

```powershell
cargo build --release
```

Then open `target\release\tinydictation.exe` and choose your language. `python deck/pack.py` packs the Stream Deck plugin. The installer is made by [GitHub Actions](.github/workflows/release.yml) from a version tag, on a clean machine.

<details>
<summary>Tests and tools</summary>

`cargo test` needs nothing more. Some ignored tests need a recording, a running copy or the internet, as the comment above each says; those and the benchmark need models in `models/`: `ar.tzf`, `en-ru-uk.tzf`, `tinylid.bin` and `silero_vad.onnx`, unpacked from `models/*.gz` of TinyASR at the commit named in [vendor/README.md](vendor/README.md).

| Command | What it does |
|---|---|
| `cargo test --release look -- --ignored` | Shows every state of the pill, one after the other |
| `cargo run --release -p dictation-core --example bench -- speech.wav ar-MA` | Measures time and memory on a recording |
| `tinydictation.exe --wav speech.wav` | Hears a recording (16 kHz, mono, 16-bit) in place of the microphone |
| `tinydictation.exe --hidden` | Starts without opening the settings |

</details>

| Folder | Job |
|---|---|
| `core/` | From sound to text: languages, Auto, live words |
| `windows/` | The shortcut, microphone, pill, settings and typing |
| `deck/` | The Stream Deck and OpenDeck plugin, a separate program |
| `installer/` | The Windows installer |
| `vendor/tinyasr/` | The speech engine |

## Thanks and licence

The speech engine and its models are [TinyASR](https://github.com/dkaraush/tinyasr), under Apache 2.0. TinyDictation itself is under the [MIT licence](LICENSE); everything else it uses is listed in [THIRD-PARTY.md](THIRD-PARTY.md), with the full texts in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt). It is not connected to Telegram, Elgato or OpenDeck.
