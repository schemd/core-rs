# Browser adapter

Run from the repository root with a Rust toolchain and Node 22 or later.

```sh
rustup target add wasm32-unknown-unknown
cargo build --offline --release --target wasm32-unknown-unknown --manifest-path integrations/web/Cargo.toml
node integrations/web/verify.mjs
```

CI publishes the module and the generated `browser.json` with the matching
tag. The manifest carries a SHA-256 checksum, the byte count, the release
version and the reference contract identity. Verify all of them before use.

## ABI 1

One worker owns one instance. A compatible implementation exports memory and
four functions without host imports. `schemd_abi()` returns `1` (`u32`). All
messages are sequences of UTF-8 strings, each prefixed with its byte length as
a little-endian `u32`. No separators or terminators are needed.

1. Call `schemd_input(total_bytes)` (`u32 -> *mut u8`) and write the frame to
   the returned address. A zero address rejects `0` or oversized requests
   (`> 540_000` bytes). Send source, title, width, height, label mode,
   standard, mode and ID prefix in order. Use decimal strings for dimensions
   and two zeros for automatic bounds. Modes are `default`, `embedded-css`,
   `full`, `light` and `dark`. The last two emit `resvg`-compatible print SVG.
2. Call `schemd_compile()` (`() -> *const u8`) once per `schemd_input` call
   and read `schemd_length()` (`u32`) bytes starting at the returned address.
   Obtain a fresh memory view after each call. A zero address and zero length
   reject malformed framing or calling `schemd_compile` without a pending
   input frame. The next `schemd_input` call invalidates the response.
3. An `ok` frame contains SVG, document JSON, geometry snapshot, sheet `x`,
   `y`, `width`, `height` and canonical source. An `error` frame contains one
   or more 7-field groups of `code`, `subcode`, `line`, `start_column`,
   `end_column`, `message` and `hint` (`0` indicates an unavailable location).
   Source length and title validation failures on well-formed frames return
   structured `error` frames. Discard the instance on traps.

A Go implementation can target this same interface without changing the UI.
Use a worker deadline and enforce host limits even with trusted binaries.
