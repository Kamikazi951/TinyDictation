# TinyDictation

Hold **Ctrl+Shift+Space**, speak, let go: the text is typed where your cursor is. Your words appear above a small pill while you speak.

- A short tap starts it too; the next press, or **✓**, ends it.
- **Esc** or **✕** throws it away. While you still hold the keys, press **Backspace** for that, because Ctrl+Shift+Esc is Windows' own Task Manager key.
- Open the program, or click its icon beside the clock, for the settings: shortcut, microphone, kind of Arabic, live text, theme (dark, light, or the same as Windows), start with Windows.

Speech is recognized on your PC, on the processor, with [TinyASR](https://github.com/dkaraush/tinyasr). Nothing is recorded to disk and nothing leaves the PC.

It uses Segoe UI, or [Thmanyah's font](https://font.thmanyah.com/) if you installed it.

Works today on Windows, in 12 kinds of Arabic.

## A button on a Stream Deck or OpenDeck

One small plugin works in both. Hold its key and speak, or tap it once to start and once to end. The key moves with your voice, shows a check mark once the text is typed, and `!` when there is something to read on the screen. TinyDictation must be running.

`cargo build --release`, then `python deck/pack.py`, makes `target/TinyDictation.streamDeckPlugin`. **Stream Deck**: open that file. **OpenDeck**: *Plugins*, then *Install from file*.

## Build

`models/` needs `ar.tzf` and `silero_vad.onnx`, unpacked from `models/*.gz` of TinyASR at the commit named in `vendor/README.md`.

```
cargo test --release
cargo build --release
cargo run --release -p dictation-core --example bench -- speech.wav ar-MA
```

`tinydictation.exe --wav speech.wav` hears a recording (16 kHz, mono, 16-bit) in place of the microphone. It opens without the settings, as with `--hidden`.

`cargo test --release look -- --ignored` shows every state of the pill, one after the other.
