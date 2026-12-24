# schemd-spice

Zero-dependency SPICE netlist export and structural import for [`schemd-core`](https://crates.io/crates/schemd-core).

- **Crate:** [crates.io/crates/schemd-spice](https://crates.io/crates/schemd-spice)
- **Docs:** [docs.rs/schemd-spice](https://docs.rs/schemd-spice)

## Installation

```sh
cargo add schemd-spice
# or install the CLI binary:
cargo install schemd-spice --features cli
```

## Capabilities

- **`schemd` → SPICE (`export_source`, `export_document`):**
  - Unifies all `ground` nets to SPICE reference node `0`.
  - Keeps different nets on different nodes. SPICE ignores case and reads `gnd` as node `0`, so of the nets `MID` and `mid` the second is exported as `mid_2`, and a net named `GND` that is separate from the ground symbol's net is exported as `GND_2`. In a circuit with no `ground` symbol, a net named `GND` keeps its name and is the reference node. Device references that differ only in case (`R1`, `r1`) get a suffix in the same way.
  - Extracts engineering values from `schemd` display labels (`"10 k\Omega"`, `"4.7 \mu F"`, `"4k7"`, `"1 M\Omega"`, `"SIN(0 1 1k)"`).
  - Supports resistors, capacitors, inductors, two-winding transformers (`L` + `K`), diodes, BJTs, MOSFETs, JFETs, independent and controlled sources (`V`, `I`, `E`, `G`, `H`, `F`), behavioral op-amps, switches, fuses, meters, and loads.
  - Emits minimal `.model` / `.subckt` cards only for referenced devices.
  - Supports strict mode (`ExportOptions::strict`) to fail closed on missing values or non-SPICE components.
- **SPICE → `schemd` (`import_spice`):**
  - Parses structural SPICE decks (`R`, `C`, `L`, `K`, `D`, `Q`, `M`, `J`, `V`, `I`, `E`, `G`, `X`, `.subckt`, `.model`) with `+` line continuations and `;` inline comments.
  - Pairs `K` coupling cards back into `transformer` components.
  - Emits canonical `schemd` DSL + typed `SchematicAst` using auto-layout.
  - Verifies topological netlist equivalence against `schemd-core` by default (`ImportOptions::verify_topology`).

## CLI

```sh
schemd-spice export circuit.schemd --strict -o circuit.cir
schemd-spice import circuit.cir --strict -o circuit.schemd
```
