# mdbook-schemd

An [mdBook](https://rust-lang.github.io/mdBook/) preprocessor powered by `schemd-core` that compiles fenced `` ```schemd `` code blocks to self-contained SVG figures at book build time.

## Install

```sh
cargo install --path .
```

## Configure `book.toml`

```toml
[preprocessor.schemd]
```
