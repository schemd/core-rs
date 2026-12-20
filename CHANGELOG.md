# Changelog

All notable changes to `schemd-core` are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.1] - 2026-12-20

### Added
- Isolated, import-free WebAssembly browser adapter (`integrations/web/`, ABI v1) with checksummed `browser.json` release manifest, published alongside CLI release binaries.
- `browser` and `capabilities` metadata fields in `schemd-core.json`.

### Changed
- Shared `SchematicBuilder` and `ComponentBuilder` boilerplate via macros while preserving per-method rustdoc comments.
- Rounded variant bounds (`Math.round`) in `tools/sync.mjs` and tightened compressed crate size gate to `115 KiB` in `tools/size.py`.

## [0.2.0] - 2026-12-20

### Added
- Official compiler conformance manifest ([`schemd-core.json`](./schemd-core.json)) verified against `@schemd/core` `1.9.0` (`69/69` reference cases, matching `schemd/web`'s `/api/conformance/v1` SHA-256 digest).
- Full crate rustdoc coverage (`#![warn(missing_docs)]`), docs.rs metadata, `keywords`, `cargo-binstall` metadata, and expanded runnable doc-tests.
- `FromStr` and `TryFrom<&str>` implementations for `Standard`, `Labels`, `Curve`, `Color`, `ComponentKind`, and all typed AST enums, plus `#[must_use]` annotations on pure methods and builders.
- Upgraded `schemd` CLI: multi-error `--check` via `Compiler::diagnose`, `--warn-overlaps`, `--emit svg|json|snapshot|description|format|ast`, `-o`/`--output <FILE>`, and positional input file support.
- End-to-end real `usvg` + `resvg` rasterization verification harness in `tools/resvg-check/` (out-of-package, keeping `schemd-core` strictly zero-dependency) wired into CI.
- `cargo-fuzz` harness in `fuzz/` with four targets (`compile`, `diagnose`, `recover`, `patch`).
- Out-of-package ecosystem integrations: Typst WebAssembly plugin (`integrations/typst-plugin/`) and `mdbook-schemd` preprocessor (`integrations/mdbook-schemd/`).
- Automated crates.io Trusted Publishing (`rust-lang/crates-io-auth-action@v1`) and cross-platform CLI release binaries in `.github/workflows/ci.yml`, plus scheduled cross-repo parity checks in `.github/workflows/parity.yml`.

### Changed
- **Breaking (SemVer safety):** Marked extensible public enums (`Code`, `Subcode`, `Family`, `Rule`, `Finding`, `ComponentKind`, `SemanticColor`, `Stroke`, `SignalKind`, `Marker`, `UmlRelation`, and component family variant enums) `#[non_exhaustive]` so future `@schemd/core` additions remain non-breaking.

## [0.1.0] - 2026-12-20

### Added
- Initial crates.io release of `schemd-core` with zero runtime, build, or dev dependencies.
- 100% byte-for-byte `@schemd/core` `1.9.0` parity across 115 component kinds, IEC 60617 drafting (resistors, gates, fixed inductors with `values_by_type`), four-terminal `transformer`, parameterized `subcircuit` expansion, draft/relative placement, `fit=wires`, orthogonal routing with bridges and junctions, netlist audit, prose description, geometry snapshots, canonical formatting, source patching, and `parse_schematic_svg` recovery.
- Typed AST (`ast`) and fluent builder (`builder`) APIs alongside the schemd DSL.
- Standalone `resvg`/`usvg`-compatible SVG renderer (`Palette::{Light, Dark, Custom}`, `to_resvg_svg`, `render_resvg_into`).
- Rich diagnostics with 9 canonical `Code`s, 36 `Subcode`s, column spans, Levenshtein typo hints, multi-error `diagnose()`, `check_label_overlaps()`, and rustc-style `Error::render_report(source)`.
