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
four functions without host imports. `schemd_abi()` returns 1. All messages
are sequences of UTF-8 strings, each prefixed with its byte length as a
little-endian u32. No separators or terminators are needed.

1. Call `schemd_input(total_bytes)` and write the frame to the returned address.
   A zero address rejects the size. Send source, title, width, height, label
   mode, standard, mode and ID prefix in order. Use decimal strings for
   dimensions and two zeros for automatic bounds. Modes are `default`,
   `embedded-css`, `full`, `light` and `dark`. The last two emit print SVG.
2. Call `schemd_compile()` and read `schemd_length()` bytes starting at the
   returned address. Obtain a fresh memory view after each call. An empty
   reply rejects malformed input. The next request invalidates the response.
3. An `ok` frame contains SVG, document JSON, geometry snapshot, sheet x, y,
   width, height and canonical source. An `error` frame contains one or more
   groups of code, subcode, line, start column, end column, message and hint.
   Zero indicates an unavailable location. Discard the instance on traps.

A Go implementation can target this same interface without changing the UI.
Use a worker deadline and enforce host limits even with trusted binaries.
