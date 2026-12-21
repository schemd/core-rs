# schemd-spice

Zero-dependency SPICE netlist export and structural import for [`schemd-core`](../../README.md).

## Capabilities

- **`schemd` → SPICE (`export_source`, `export_document`):**
  - Unifies all `ground` nets to SPICE reference node `0`.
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
cargo run --features cli -- export circuit.schemd -o circuit.cir
cargo run --features cli -- import circuit.cir -o circuit.schemd
```
