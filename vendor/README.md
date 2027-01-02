`tinyasr/` is a copy of `src/`, `include/`, `Cargo.toml`, `README.md` and `LICENSE` from
https://github.com/dkaraush/tinyasr at commit 82df8aaa266baacd80f54f80459028dd24e55b31 (Apache-2.0).
It is copied because the repository itself carries more than 1 GB of models. List any change made here.

The models come from commit c2e03f26442ab2e4b9e14c3919a85eede2f86d84, see `core/src/langs.rs`; they are the same in both.

Changed, marked "TinyDictation": in `src/session.rs`, `finish_here` no longer calls `stream.finish()` and `close_last()`.
Both cost time at the moment when the user waits for the text, and the second can put "..." behind it.
`src/lib.rs` therefore allows unused code.
