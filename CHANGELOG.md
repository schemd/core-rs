# Changelog

All notable changes to `schemd-core` are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

This version follows `@schemd/core` `1.11.1` and the label fix that was merged after it ([schemd/core#54](https://github.com/schemd/core/pull/54)).

### Added

- `enclosure=none` draws any of the eight transistor types without its circle, as in [schemd/core#56](https://github.com/schemd/core/pull/56). The circle stays the default. In the builder, use `.enclosure(TransistorEnclosure::None)`. Pins, wire routes and netlists are the same with both values.

### Fixed

- The electrical symbols follow [schemd/core#56](https://github.com/schemd/core/pull/56). Transistor arrows show the polarity of each type and the open switch and relay leads reach their pins.
- Quantum wires stop at hollow controls and target boxes. Each target has a wider box. Long operator names turn with vertical wires. IEC gate labels stay upright.
- Text inside gates, blocks and meters is no longer outlined when a stylesheet sets the stroke of a token.
- A `delay` or `barrier` on one wire keeps its height with `fit=wires`.
- The faces of UML deployment boxes meet at their corners. A package has its tab at the top left, including when resized. Port positions and netlists stay the same.
- The label of a `voltage` or `current` above its arrow moves up when it has a subscript, and one below its arrow moves down when it has a superscript. Before, the `1` of `I_1` lay on the arrowhead.
  - Labels without such a script keep their position, and so do all labels beside a vertical arrow. The netlist and the wires are the same.
  - With automatic bounds the sheet can grow by a few units. On a full sheet with fixed `bounds`, the label can now cross the edge, which is an error. Choose another `side` or a larger sheet.
- `check_annotation_overlaps` reports a wire between such a label and its arrow, and `side=auto` avoids it. On a crowded sheet the reference can take another place.
- Labels that are not well formed, such as `I_\rm{1` and `I_{_}`, are read as in `@schemd/core`. Offsets of deeply nested scripts round as they do there.

## [0.4.1] - 2026-12-31

This release makes the compiler faster and smaller. The public API is the same as in `0.4.0`.

### Changed

- Automatic placement checks groups of nearby parts together. It keeps the same placement order and charges the same comparison budget when a whole group can be skipped.
- The router reuses its search buffers and indexes component bodies, labels and wire terminals. Net construction records each terminal on its first visit and preserves source order.
- `check_label_overlaps` searches nearby parts and wires while keeping the same order for reported conflicts and suggested positions.
- SVG and document JSON writers use fewer temporary strings. Standalone SVG rendering reuses decoded artwork for repeated symbols, including when different kinds alternate.
- The build script packs SVG artwork with a reusable frequency table. The CLI and browser builds use more compact symbol data.
- The router counts its work by grid cell and search step. Dense sheets that stopped with `routing work limit` in `0.4.0` compile now, and sheets with many curved wires compile faster.
- `tools/sync.mjs` generates the compact symbol tables, and the parity workflow checks that `src/generated.rs` matches it.

### Fixed

- Bridge endpoints and the coordinates of parts are rounded to thousandths before they are written. The SVG and the document JSON could print a value such as `144.44400000000002`.
- A part in a subcircuit whose position ends in half a thousandth is rounded as in `@schemd/core`. It could be 0.001 units off.
- When separate straight wires touch, the error names the same line as `@schemd/core`: that of the later wire in the first pair in source order.

## [0.4.0] - 2026-12-28

This release follows `@schemd/core` `1.11.0`, which changes how wires meet at a test point.

### Before you upgrade

- Drawings with a test point are different now. A stored drawing can therefore change. Junctions keep theirs, unless connections close a loop or a wire covered the marker of another one.
- A test point with a long name near the right edge of the sheet can be refused, because its text is on that side.

### Changed

- The name and the value of a test point stand at its upper right, where a junction has them. Use `label-pos=top` to put them above the circle. A part placed beside a test point keeps its gap from this text.

### Fixed

- Wires written to a test point meet at its centre, from any side. Only the first one reached it before, and the others joined that wire nearby.
- A wire that carries a `triangle` or a `diamond` to a test point enters the marker from its back.
- A fifth wire at a junction or a test point joins its net beside it. A junction with five wires had no route in `0.3.1`.
- A net without a route is drawn again with the wires that carry a marker first, so they get a side of their own.
- A wire to a test point goes round its name and its value. Both can stand in the way when `label-pos` is set.
- When a connection is written twice, the order of the two lines does not change the drawing of the pair, also when only the stroke, the width or the label differs. The second one follows the wires of its net if it has no way of its own.
- A trunk in one net no longer changes how the wires of a net with a test point or a loop are ordered. The other nets keep the order of the source, and are drawn again in another order only when a wire has no route.
- In a net where connections close a loop, the color decides which wire is on top. The order of the lines decided it before. All other nets keep that order.

## [0.3.1] - 2026-12-27

### Before you upgrade

- Drawings of parts with options that change their shape are different now, because they match `@schemd/core`. A stored drawing can therefore change. Parts with default options keep their drawing.
- A sheet smaller than 64 units has a new origin, because the extra space is now the same on both sides.

### Changed

- `to_svg` and the `resvg` output draw the real symbol of a part with counts. Before, a gate with three inputs was a box with the word `and` in it.

### Fixed

- The figure modes draw gates, digital blocks and quantum gates with their own number of inputs, outputs, controls, targets and wires. Before, they drew the default symbol.
- The figure modes draw the operator of a `controlled` gate.
- A flip-flop or a comparator with `inputs` or `outputs` has the same height as in `@schemd/core`.
- The document JSON gives the `controls` and `targets` of `cz`, `cphase`, `swap` and `toffoli` from the source. It lists `rows` and `rails` only when a wire sets them.
- A fitted `cnot` and other fitted gates have the same height as in `@schemd/core`, and the terminal on the lowest rail points down.
- Sizes and terminals of UML boxes are rounded to the nearest 0.001 units, so a width such as `317.125` gives the same drawing as `@schemd/core`.
- Text such as `@1` or `VAL` in IC pins, the rows of a UML box or a quantum gate is printed as written.
- `to_svg` and the `resvg` output draw UML `attributes`, `operations` and `details` even when the box keeps its default size.

## [0.3.0] - 2026-12-27

This release follows `@schemd/core` `1.10.1`, which adds directed references for voltage and current.

### Before you upgrade

- `Limits`, `SchematicAst` and `SubcircuitDecl` have a new public field, `annotations`. Code that writes one of these structures with every field needs the new field, or `..Default::default()`.
- The figure modes no longer print the name of a block that has an empty label, and UML boxes grow with their text. A stored drawing can therefore change.

### Added

- `voltage ... across` and `current ... along` references in the source, the typed AST and the builder. A reference has no effect on the netlist, the audit or the routes.
- `Document::annotations()` gives each reference with its terminals, its place on the sheet and, for a current between two parts, the wire that it follows.
- `Document::check_annotation_overlaps()` lists the parts, labels and wires under a reference. `schemd --warn-overlaps` prints them.
- `Limits::annotations`, which is 512 by default.
- The `Subcode`s `SelfAnnotation`, `MissingCurrentBranch`, `AmbiguousCurrentBranch`, `CompetingAnnotation` and `AnnotationLimit`. The enum now has 41 codes.
- References in the document JSON, the canonical format, the prose description, the full SVG mode, `parse_schematic_svg` and the `resvg` output.

### Changed

- `patch_source` removes the references of a part that it removes with its connections. It also removes the currents that follow a removed connection.
- The published crate holds the source and the benchmark. The tests stay in the repository.

### Fixed

- The figure modes draw the attribute and operation rows of UML classifiers and the details of a state. Before, these boxes kept their default size, and long text ran outside them.
- Long labels of a quantum gate are fitted to the box, as `@schemd/core` does.
- The document JSON of digital and quantum parts lists `orientation` in the same place as `@schemd/core`. This also gives such drawings the same default element identifiers.
- Routed points are rounded to 0.001 units, so a coordinate such as `248.33300000000003` no longer appears in the SVG.
- A spelling hint is the same on every run when two names are equally close.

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
