# Changelog

All notable changes to `schemd-spice` are documented in this file. The compiler has its own
[changelog](https://github.com/schemd/core-rs/blob/main/CHANGELOG.md).

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this crate adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.5.0] - 2027-01-01

### Changed

- The crate requires `schemd-core` 0.5.0, which follows `@schemd/core` 1.12.0. Types of `schemd-core` are part
  of the API here, so a program that uses both crates has to update them together.

## [0.4.1] - 2026-12-31

### Changed

- Import and export spend less time assigning suffixes when hierarchical names or case variants map to the same identifier. Explicit suffixes stay reserved, and names are still assigned in source order.
- Import parses simple cards with fewer allocations and reuses the terminal lists for topology verification. Parameter expressions, continuations and strict-mode diagnostics keep their existing handling.
- Export writes cards directly into the output buffer, reuses node names and emits each referenced model once in sorted order.
- Standalone builds offer `--profile small --features cli` for the CLI and `--profile compact --lib` for the Rust library archive. Both profiles optimize for size and abort on panic. Use `--release` for speed.

## [0.4.0] - 2026-12-29

### Changed

- The crate requires `schemd-core` 0.4.0, which follows `@schemd/core` 1.11.0. Types of `schemd-core` are part
  of the API here, so a program that uses both crates has to update them together.

## [0.3.0] - 2026-12-27

### Changed

- The crate requires `schemd-core` 0.3.0, which reads the directed references of `@schemd/core` 1.10.1. A
  voltage or current reference in a drawing has no effect on the exported netlist.

## [0.2.0] - 2026-12-25

This release keeps names apart that SPICE reads as one, and reports the information that a conversion
loses. Strict mode therefore refuses some circuits and netlists that 0.1.0 accepted.

### Before you upgrade

- Some node and part names in exported netlists change. A script that reads the voltage of `mid` may need
  `mid_2`. `ExportOutput::node_map` gives the node of each net.
- Strict import now fails on every reported loss of circuit information, and strict export fails when a
  unit does not fit its part.
- Line 1 of a netlist is the title. If a netlist begins with a part, add a line with `*` above it.

### Added

- Import reports a loss with its line number, as a warning by default and as an error in strict mode. This
  covers the frequency of a `SIN` source, initial conditions such as `IC=2`, device settings, and
  directives such as `.ic` and `.include`. The README has the full table.
- A numeric `.param` is written into the values that use it. An expression, or a name with two values, is
  reported.
- Export reports a unit that does not fit the part, such as `2.2 V` on a resistor.
- The lines from `.control` to `.endc` are skipped on import. A block without `.endc` is an error.

### Changed

- Nets whose names differ only in case stay separate, so `MID` and `mid` become `MID` and `mid_2`. Parts such
  as `R1` and `r1` become `R1` and `r1_2`.
- A net named `GND` becomes `GND_2` when the ground symbol is on another net. In a circuit with no ground
  symbol, the net keeps its name and is the reference node.
- A title such as `Rectifier with load bank` is no longer read as a resistor. A complete part on line 1 that
  shares nodes with the rest of the netlist is still kept, with the report `missing-title`.
- Dropped transistor substrate and bulk nodes are errors in strict mode.

### Fixed

- A 10:1 transformer was imported as 1:1.
- `10M` on a `G` source was copied as `10M`, which schemd reads as mega. It means milli in SPICE.
- `10µ` on a capacitor was read as 10 F.
- The expression `2*RV` was read as the number 2. It is now kept as text and reported.

## [0.1.0] - 2026-12-21

First release on crates.io. It requires `schemd-core` 0.2.1 and Rust 1.85 or later.

### Added

- Export of a schemd drawing as a SPICE netlist for ngspice or LTspice, with `export_source` and
  `export_document`. Ground becomes node `0`, labels such as `4k7` become values, and default models are
  written only for the parts that need them.
- Import of a SPICE netlist as schemd text with `import_spice`. The result is compiled, and its connections
  are compared with those of the netlist.
- Strict mode for both directions, and a command line program behind the `cli` feature.
