// Typst wrapper for the native `schemd-core` WebAssembly plugin.
// Build the WASM module first:
//   cargo build --manifest-path Cargo.toml --target wasm32-unknown-unknown --release

#let _schemd = plugin("target/wasm32-unknown-unknown/release/schemd_typst_plugin.wasm")

/// Render a `schemd` schematic string as a native Typst vector image.
///
/// - `source`: schemd DSL source string (or raw block text)
/// - `fence`: optional fence string, e.g. `schemd standard="iec" title="Divider"`
/// - `palette`: `"light"` (default) or `"dark"`
/// - `width`: optional Typst length (default `auto`)
#let schemd(source, fence: "", palette: "light", width: auto) = {
  let text = if type(source) == content and source.func() == raw {
    source.text
  } else {
    str(source)
  }
  let svg = _schemd.render(bytes(text), bytes(fence), bytes(palette))
  image(svg, format: "svg", width: width)
}
