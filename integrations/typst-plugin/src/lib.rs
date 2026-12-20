//! Typst WebAssembly plugin powered by `schemd-core`.
//!
//! Renders schemd DSL directly to `usvg`-compatible standalone SVG bytes
//! suitable for `image(bytes, format: "svg")` inside Typst documents.

use schemd_core::{Compiler, Palette, parse_fence};
use wasm_minimal_protocol::*;

initiate_protocol!();

/// Compile `source` with `fence` info string (empty for defaults) and `palette` (`"light"` or `"dark"`).
#[wasm_func]
pub fn render(source: &[u8], fence: &[u8], palette: &[u8]) -> Result<Vec<u8>, String> {
    let source = std::str::from_utf8(source).map_err(|e| e.to_string())?;
    let fence = std::str::from_utf8(fence).map_err(|e| e.to_string())?.trim();
    let palette = match std::str::from_utf8(palette).map_err(|e| e.to_string())?.trim() {
        "dark" => Palette::Dark,
        _ => Palette::Light,
    };
    let opts = if fence.is_empty() {
        Default::default()
    } else {
        parse_fence(fence).map_err(|e| e.to_string())?
    };
    let mut compiler = Compiler::default();
    let doc = compiler
        .compile_with(source, opts)
        .map_err(|e| e.render_report(source))?;
    let svg = doc
        .to_resvg_svg(palette)
        .map_err(|e| e.render_report(source))?;
    Ok(svg.into_bytes())
}
