# schemd-core

A native Rust compiler for [schemd](https://github.com/schemd/core) diagrams with **zero dependencies** (runtime, build, and tests all use only Rust's standard library).

It targets full byte-for-byte compatibility with **`@schemd/core` 1.11.1** and the label fix merged after it, providing both the schemd DSL and a strongly typed Rust AST & fluent builder API, `resvg` / `usvg`-compatible SVG output alongside `@schemd/core` figure modes, and rich source-annotated diagnostics.

[Compile circuit diagrams to SVG in Rust](https://schemd.johnowolabiidogun.dev/packages/core-rs) · [API reference](https://docs.rs/schemd-core) · [Circuit playground](https://schemd.johnowolabiidogun.dev/playground)

## Features

- **Zero dependencies** — no runtime, build, or dev-dependency crates; builds and tests completely offline.
- **Full `@schemd/core` parity** — 115 component kinds, IEC 60617 resistors/gates/fixed inductors (`values_by_type`), four-terminal `transformer`, parameterized `subcircuit` expansion, relative & draft placement, `fit=wires`, orthogonal routing with bridges and junctions, directed voltage and current references, netlist audit, prose description, geometry snapshots, canonical formatting, source patching, and full-mode SVG decompilation (`parse_schematic_svg`).
- **Typed AST & Fluent Builder API** — strongly typed `ComponentKind` (all 115 kinds), `Orientation`, `SemanticColor`, `Color`, `Standard`, `Labels`, `LabelPosition`, `Curve`, `Marker`, `SignalKind`, `UmlRelation`, family variant enums (all implementing `Display`, `FromStr`, and `TryFrom<&str>`), `SchematicAst`, and `SchematicBuilder` with lossless round-tripping to/from the DSL.
- **`resvg` / `usvg` compatibility** — `to_svg()`, `render_into()`, and `to_resvg_svg(Palette::Light | Palette::Dark | Palette::Custom(...))` emit bare standalone SVG with explicit concrete colors, no CSS `var(...)`, no `<style>`, no `currentColor`, inline colored wire markers, and numeric user-unit `<tspan>` geometry — verified in CI against real `usvg` + `resvg` rasterization.
- **Rich error reporting** — 9 canonical error codes, 41 fine-grained `Subcode`s, 1-based line/column spans, typo suggestions (bounded Levenshtein distance), valid port/option hints, multi-error `diagnose()`, pure-geometry `check_label_overlaps()`, and rustc-style `Error::render_report(source)`.
- **Fast & compact** — `#![forbid(unsafe_code)]`, Rust 2024 edition (MSRV 1.85). Exclude SVG rendering and symbol artwork with `--no-default-features`.

## Browser integration

The [web adapter](https://github.com/schemd/core-rs/tree/main/integrations/web)
builds independently of the published crate as an import-free WebAssembly module
targeting ABI v1. Releases include `schemd_browser.wasm` and `browser.json`
alongside the CLI archives.

## Installation

```sh
cargo add schemd-core
# or install the CLI binary:
cargo install schemd-core --features cli
# or via cargo-binstall:
cargo binstall schemd-core
```

## DSL Usage

```rust
use schemd_core::{Compiler, Palette, parse_fence};

let source = r#"source:V1 "5 V" at (120,150) #blue [type=battery]
resistor:R1 "10 k\Omega" right-of V1 by 100 #amber
V1.out -> R1.in #blue [ortho net=SUPPLY]"#;

let mut compiler = Compiler::default();
let options = parse_fence(r#"schemd title="Bias resistor" standard="iec""#)?;
let doc = compiler.compile_with(source, options)?;
assert_eq!(doc.nets()[0].name, Some("SUPPLY"));
assert_eq!(doc.wires()[0].from.port, "positive");
assert_eq!(doc.components()[1].option("standard"), Some("iec"));
assert!(doc.audit().is_empty());
#[cfg(feature = "svg")]
let svg = doc.to_resvg_svg(Palette::Light)?;
# Ok::<(), schemd_core::Error>(())
```

## Voltage and current references

A reference gives a voltage or a current its name and direction. It does not change the netlist.

```rust
use schemd_core::{Quantity, compile};

let doc = compile(r#"source:V1 "5 V" at (120,180) #blue [type=battery]
resistor:R1 "1 k\Omega" at (320,180) #amber
V1.out -> R1.in #blue [ortho]
voltage "V_R" across R1.in -> R1.out
current "I" along V1.out -> R1.in"#)?;

let [v, i] = doc.annotations() else { unreachable!() };
assert_eq!(doc.endpoint(v.from), "R1.in"); // positive terminal
assert!(matches!(i.quantity, Quantity::Current(_)));
assert_eq!(i.wire, Some(0));
assert_eq!(doc.nets().len(), 1);
# Ok::<(), schemd_core::Error>(())
```

The builder has the methods `voltage` and `current`. `Limits::annotations` allows 512 references by default.

## Typed AST & Fluent Builder API

```rust
use schemd_core::{
    Orientation, Palette, SchematicBuilder, SemanticColor, SourceType, Standard,
    TransformerCore, TransformerDots,
};

let builder = SchematicBuilder::new()
    .title("Isolated IEC stage")
    .standard(Standard::Iec)
    .source("V1", |c| c.label("12 V").at(80.0, 180.0).color(SemanticColor::Blue).source_type(SourceType::VoltageAc))
    .inductor("L1", |c| c.label(r"10 \mu H").at(260.0, 120.0).color(SemanticColor::Purple))
    .transformer("T1", |c| c.label("1:2").at(480.0, 180.0).color(SemanticColor::Cyan).core(TransformerCore::Iron).dots(TransformerDots::Same))
    .resistor("RL", |c| c.label(r"1 k\Omega").at(700.0, 180.0).color(SemanticColor::Emerald).orientation(Orientation::Down))
    .ground("G1", |c| c.at(260.0, 320.0).color(SemanticColor::Slate))
    .ground("G2", |c| c.at(590.0, 320.0).color(SemanticColor::Slate))
    .wire(("V1", "positive"), ("L1", "in"), |w| w.ortho().color(SemanticColor::Blue))
    .wire(("L1", "out"), ("T1", "primary-in"), |w| w.ortho().color(SemanticColor::Purple))
    .wire(("T1", "primary-out"), ("G1", "in"), |w| w.ortho().color(SemanticColor::Slate))
    .wire(("V1", "negative"), ("G1", "in"), |w| w.ortho().color(SemanticColor::Slate))
    .wire(("T1", "secondary-in"), ("RL", "in"), |w| w.ortho().color(SemanticColor::Cyan))
    .wire(("RL", "out"), ("G2", "in"), |w| w.ortho().color(SemanticColor::Emerald))
    .wire(("T1", "secondary-out"), ("G2", "in"), |w| w.ortho().color(SemanticColor::Slate));

#[cfg(feature = "svg")]
let svg = builder.to_resvg_svg(Palette::Light)?;
# Ok::<(), schemd_core::Error>(())
```

## CLI

```sh
cargo build --locked --profile small --features cli
printf '%s\n' 'resistor:R1 "10 k" at (120,100) #amber' |
  target/small/schemd --fence 'schemd title="R1"' --palette light -o resistor.svg
target/small/schemd --check --warn-overlaps circuit.schemd
target/small/schemd --emit json circuit.schemd
```

- `--mode resvg|static|embedded-css|full`, `--palette light|dark`, `--standalone`
- `--emit svg|json|snapshot|description|format|ast`
- `--check` runs multi-error `Compiler::diagnose` and prints caret-annotated diagnostics and hints to stderr; `--warn-overlaps` reports the labels and references that overlap another element.

## Companion Crates & Integrations (in-repo, excluded from published `schemd-core`)

- **SPICE interoperability (`schemd-spice`):** [`crates/schemd-spice/`](./crates/schemd-spice/) ([crates.io](https://crates.io/crates/schemd-spice) · [docs.rs](https://docs.rs/schemd-spice)) — `cargo add schemd-spice` for zero-dependency `schemd` → SPICE netlist export and structural SPICE → `schemd` import with netlist-equivalence verification and CLI (`cargo install schemd-spice --features cli`).
- **KiCad interoperability (`schemd-kicad`):** [`crates/schemd-kicad/`](./crates/schemd-kicad/) ([crates.io](https://crates.io/crates/schemd-kicad) · [docs.rs](https://docs.rs/schemd-kicad)) — `cargo add schemd-kicad` for zero-dependency KiCad 6/7/8/9 (`.kicad_sch`) schematic import (layout preservation, symbol mapping, IC fallback, netlist verification), KiCad `.net` netlist export, and CLI (`cargo install schemd-kicad --features cli`).
- **Typst WASM plugin:** [`integrations/typst-plugin/`](./integrations/typst-plugin/) renders `schemd` diagrams natively inside Typst documents via WebAssembly.
- **mdBook preprocessor:** [`integrations/mdbook-schemd/`](./integrations/mdbook-schemd/) compiles fenced `` ```schemd `` blocks into self-contained SVGs during `mdbook build`.
- **Real `resvg` verification:** [`tools/resvg-check/`](./tools/resvg-check/) rasterizes every component kind, palette, marker, and math label through `usvg` + `resvg`.
- **Fuzzing:** [`fuzz/`](./fuzz/) provides `cargo-fuzz` targets for `compile`, `diagnose`, `recover`, and `patch`.

## Verification

```sh
cargo test --locked --no-default-features
SCHEMD_REPORT=target/semantic-report.json cargo test --locked --all-features
cargo clippy --locked --all-targets --all-features -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features
cargo fmt --check
cargo bench --locked --bench compile
cargo build --locked --profile small --features cli
python3 tools/check.py target/small/schemd
cargo package --locked --offline
python3 tools/size.py
```

See [CHANGELOG.md](./CHANGELOG.md) for release notes. MIT licensed.
