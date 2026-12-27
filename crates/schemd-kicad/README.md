# schemd-kicad

Zero-dependency KiCad 6/7/8/9 (`.kicad_sch`) schematic importer and KiCad S-expression netlist (`.net`) exporter for [`schemd-core`](https://crates.io/crates/schemd-core).

- **Examples:** [Read KiCad schematics and export netlists](https://schemd.johnowolabiidogun.dev/packages/kicad)
- **Crate:** [crates.io/crates/schemd-kicad](https://crates.io/crates/schemd-kicad)
- **Docs:** [docs.rs/schemd-kicad](https://docs.rs/schemd-kicad)
- **Release notes:** [CHANGELOG.md](https://github.com/schemd/core-rs/blob/main/crates/schemd-kicad/CHANGELOG.md)

## Installation

```sh
cargo add schemd-kicad
# or install the CLI binary:
cargo install schemd-kicad --features cli
```

## Capabilities

- **KiCad `.kicad_sch` → `schemd` (`import_kicad_sch`):**
  - Zero-dependency S-expression parser with 1-based line tracking and nesting-depth bounds.
  - Resolves embedded `lib_symbols` (including multi-unit sub-symbols and `(extends ...)` inheritance) and applies exact KiCad pin rotation and mirroring transforms.
  - Extracts connectivity across wires, T-junctions, explicit `(junction ...)` dots, local/global/hierarchical labels, and global `power:*` symbols (without merging crossing wires that lack a junction).
  - Maps standard `Device:*`, `power:*`, `Transistor_*`, `Amplifier_Operational:*`, `Switch:*`, and `Simulation_SPICE:*` symbols to native `schemd` primitives, and falls back to side-pinned `ic` components for arbitrary ICs and MCUs.
  - Preserves KiCad layout coordinates (`LayoutMode::Preserve`, with automatic overlap-safe scaling) or delegates to `schemd`'s auto-layout (`LayoutMode::Auto`).
  - Verifies topological netlist equivalence against `schemd-core` by default (`ImportOptions::verify_topology`).
- **`schemd` → KiCad `.net` (`export_kicad_netlist`, `export_kicad_netlist_document`):**
  - Emits KiCad S-expression netlists (`(export (version "E") ...)`) for PCB / inspection workflows.

## CLI

```sh
schemd-kicad import board.kicad_sch -o board.schemd
schemd-kicad export-netlist circuit.schemd -o circuit.net
```
