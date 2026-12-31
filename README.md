# TinyDictation

Hold **Ctrl+Shift+Space**, speak, let go: the text is typed where your cursor is. Your words appear above a small pill while you speak.

- A short tap starts it too; the next press, or **✓**, ends it.
- **Esc** or **✕** throws it away. While you still hold the keys, press **Backspace** for that, because Ctrl+Shift+Esc is Windows' own Task Manager key.
- The bars show only what the microphone hears: still dots in silence, green while you speak.
- **Click the text** to stop and change it: type, select, paste, undo. Put the cursor anywhere, press the shortcut or **Speak**, and your words go there. **Enter** or **✓** types it all where you began.
- Open the program, or click its icon beside the clock, for the settings: shortcut, microphone, language, live text, copy to clipboard (off at first; without it your clipboard is never touched), theme, start with Windows.

## Languages

73 languages, some in several kinds: 12 of Arabic, Latin and Cyrillic Uzbek, and so on. Choose one, or **Auto**, which listens and picks among the languages you have on this PC.

A language is one download of 30 to 40 MB, from [TinyASR's page on GitHub](https://github.com/dkaraush/tinyasr/tree/main/models), and is checked against the number that git gives the file there. It is kept in `%LOCALAPPDATA%\TinyDictation\models`. That is the only time the program goes online.

Speech is recognized on your PC, on the processor, with [TinyASR](https://github.com/dkaraush/tinyasr). Nothing you say is recorded to disk or leaves the PC.

It uses Segoe UI, or [Thmanyah's font](https://font.thmanyah.com/) if you installed it.

Works today on Windows.

## A button on a Stream Deck or OpenDeck

One small plugin works in both. Hold its key and speak, or tap it once to start and once to end. The key moves with your voice, shows a check mark once the text is typed, and `!` when there is something to read on the screen. TinyDictation must be running.

`cargo build --release`, then `python deck/pack.py`, makes `target/TinyDictation.streamDeckPlugin`. **Stream Deck**: open that file. **OpenDeck**: *Plugins*, then *Install from file*.

## Build

The program gets its models by itself. The tests that need some, and the benchmark, look in `models/`: `ar.tzf`, `en-ru-uk.tzf`, `tinylid.bin` and `silero_vad.onnx`, unpacked from `models/*.gz` of TinyASR at the commit named in `vendor/README.md`. The program finds models there too.

```
cargo test --release
cargo build --release
cargo run --release -p dictation-core --example bench -- speech.wav ar-MA
```

`tinydictation.exe --wav speech.wav` hears a recording (16 kHz, mono, 16-bit) in place of the microphone. It opens without the settings, as with `--hidden`.

`cargo test --release look -- --ignored` shows every state of the pill, one after the other.
