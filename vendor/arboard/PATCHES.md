# Changes to arboard 3.6.1

Upstream: `arboard` 3.6.1 from crates.io. `upstream.patch` in this folder
is the exact diff from it (`patch -p1 < upstream.patch` inside an unpacked
`arboard-3.6.1`). Upstream's `examples/`, `tools/`, `.github/`,
`.gitignore`, `rustfmt.toml`, `Cargo.lock` and `Cargo.toml.orig` are not
copied. The changes are marked "ApexDesk patch"; vendor/README.md explains
them.

| File | Lines added / removed | Why |
|---|---|---|
| `Cargo.toml` | +1 / -0 | the `NSData` feature of objc2-foundation, for the pasteboard's data |
| `src/lib.rs` | +22 / -0 | `Get::format()`, `Get::formats()`, `Set::formats()`: one copy in several formats, named by MIME type |
| `src/platform/linux/x11.rs` | +118 / -2 | the same on X11, by atom; text also served as `text/plain`, `text/plain;charset=utf-8` and `TEXT` (what XWayland asks for) |
| `src/platform/windows.rs` | +116 / -7 | `text/html` as "HTML Format" with its header, `text/rtf` as "Rich Text Format", other names as registered formats; an image's converted pixels after its header, and `GlobalFree` for `GlobalAlloc`'s memory |
| `src/platform/osx.rs` | +136 / -9 | all formats in one pasteboard item: text, HTML and RTF as the system's types, others as `com.apexdesk.<name>` |
| `src/platform/linux/mod.rs` | +26 / -0 | the Wayland data-control backend says it can't (smithay-clipboard does it there) |
