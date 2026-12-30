# TinyDictation

Hold **Ctrl+Shift+Space**, speak, let go: the text is typed where your cursor is. A short tap starts it too, and the next press ends it. **Esc** throws it away; while you still hold the keys, press **Backspace** for that, because Ctrl+Shift+Esc is Windows' own Task Manager key.

Speech is recognized on your PC, on the processor, with [TinyASR](https://github.com/dkaraush/tinyasr). Nothing is recorded to disk and nothing leaves the PC.

First stage: Windows, Moroccan Arabic, plain look.

## Build

`models/` needs `ar.tzf` and `silero_vad.onnx`, unpacked from `models/*.gz` of TinyASR at the commit named in `vendor/README.md`.

```
cargo test --release
cargo build --release
cargo run --release -p dictation-core --example bench -- speech.wav ar-MA
```

`tinydictation.exe --wav speech.wav` hears a recording (16 kHz, mono, 16-bit) in place of the microphone.
