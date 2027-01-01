# Changelog

All notable changes to `schemd-kicad` are documented in this file. The compiler has its own
[changelog](https://github.com/schemd/core-rs/blob/main/CHANGELOG.md).

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this crate adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.4.0] - 2027-01-01

### Changed

- The crate requires `schemd-core` 0.5.0, which follows `@schemd/core` 1.12.0. Types of `schemd-core` are part
  of the API here, so a program that uses both crates has to update them together.

## [0.3.1] - 2026-12-31

### Changed

- Large sheets import faster. The importer uses a spatial index to find nearby pins, junctions and labels along each wire and to choose a safe scale for preserved layouts. It keeps the same contact tolerance, net order and topology check.
- Importing repeated symbol references and pin names reuses the next available suffix. Netlist export writes quoted values directly to the output buffer.
- Standalone builds offer `--profile small --features cli` for the CLI and `--profile compact --lib` for the Rust library archive. Both profiles optimize for size and abort on panic. Use `--release` for speed.

### Fixed

- A symbol that inherits through several levels of `extends` could receive the same pins twice depending on the order of the library definitions. The importer now reads the original definitions before applying inheritance.

## [0.3.0] - 2026-12-29

### Changed

- The crate requires `schemd-core` 0.4.0, which follows `@schemd/core` 1.11.0. Types of `schemd-core` are part
  of the API here, so a program that uses both crates has to update them together.

## [0.2.0] - 2026-12-27

### Changed

- The crate requires `schemd-core` 0.3.0, which reads the directed references of `@schemd/core` 1.10.1. A
  voltage or current reference in a drawing has no effect on the exported netlist.

## [0.1.0] - 2026-12-21

First release on crates.io. It requires `schemd-core` 0.2.1 and Rust 1.85 or later.

### Added

- Import of a KiCad 6, 7, 8 or 9 schematic (`.kicad_sch`) as schemd text with `import_kicad_sch`. Common
  symbols become schemd parts, and any other chip becomes an `ic` with its pins on the sides.
- A choice of arrangement. `LayoutMode::Preserve` keeps the positions of the sheet and scales them so that parts do
  not overlap, while `LayoutMode::Auto` lets the compiler place the parts.
- A check that compares the connections of the result with those of the sheet. Wires that cross without a
  junction stay separate.
- Export of a schemd drawing as a KiCad netlist (`.net`) with `export_kicad_netlist`.
- Strict mode, and a command line program behind the `cli` feature.
