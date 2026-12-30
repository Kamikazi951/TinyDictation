# Notes for the Android stage

From reading [TinyDictate](https://github.com/deepakness/TinyDictate) (MIT, v1.3.2, read on 2026-12-30; nothing copied). It uses TinyASR at the same commit as we do.

How it works: it is a keyboard of its own (`InputMethodService`). The user switches to it with the globe key, speaks, and switches back. It says plainly that the microphone keys of Gboard and Samsung Keyboard cannot be redirected, which agrees with what we found. Our button above the user's own keyboard avoids that switch.

Worth doing the same way:

- **A keyboard as plan B.** If the microphone does not work from our accessibility button, an `InputMethodService` can both listen and type, without the accessibility permission.
- **Speech service.** A `RecognitionService` makes the engine available to keyboards that allow a choice (HeliBoard, FlorisBoard).
- **Language detection.** Keep the sound from half a second before the speech, ask TinyLID among the chosen languages only, then play the kept sound to the recognizer, so no first word is lost.
- **Native build.** `cargo build --features c-api --target aarch64-linux-android` gives a static library; a small C file joins it to Kotlin.
- **Speed.** The engine thread is pinned to the big cores, with at most 4 threads.
- **Undo.** Before deleting its text, it checks that the text before the cursor is still what it wrote.

Different for us: it is built with Expo/React Native; we stay with plain Kotlin for a smaller app.
