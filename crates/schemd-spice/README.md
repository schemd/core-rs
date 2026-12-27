# schemd-spice

Zero-dependency SPICE netlist export and structural import for [`schemd-core`](https://crates.io/crates/schemd-core).

- **Examples:** [Import and export SPICE netlists](https://schemd.johnowolabiidogun.dev/packages/spice)
- **Crate:** [crates.io/crates/schemd-spice](https://crates.io/crates/schemd-spice)
- **Docs:** [docs.rs/schemd-spice](https://docs.rs/schemd-spice)
- **Release notes:** [CHANGELOG.md](https://github.com/schemd/core-rs/blob/main/crates/schemd-spice/CHANGELOG.md)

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
  - Supports strict mode (`ExportOptions::strict`) to fail closed on missing values, non-SPICE components, or a unit that does not fit the part (`resistor "2.2 V"`). Without strict mode these are warnings.
- **SPICE → `schemd` (`import_spice`):**
  - Parses structural SPICE decks (`R`, `C`, `L`, `K`, `D`, `Q`, `M`, `J`, `V`, `I`, `E`, `G`, `X`, `.subckt`, `.model`) with `+` line continuations and `;` inline comments.
  - Pairs `K` coupling cards back into `transformer` components.
  - Reports circuit information that the drawing cannot hold, with the line number: a warning, or an error in strict mode (`ImportOptions::strict`). See [What import keeps and drops](#what-import-keeps-and-drops).
  - Emits canonical `schemd` DSL + typed `SchematicAst` using auto-layout.
  - Verifies topological netlist equivalence against `schemd-core` by default (`ImportOptions::verify_topology`).

## What import keeps and drops

A drawing holds parts, connections and one label for each part. Import keeps what fits in that and reports the rest.

| In the deck | In the drawing | Report |
|---|---|---|
| Line 1 | The title, as in SPICE. A `*` in front of it is removed | None, or the warning `title-like-part` when it starts like a part (`R9 a b 1k`), in strict mode too |
| Line 1 that is a complete part and shares nodes with the rest of the deck, such as `V1 in 0 5` | Kept as a part, although SPICE reads it as the title | `missing-title` |
| Names, nodes, and plain numbers such as `4.7k` or `10MEG` | Kept; numbers are rounded to six decimals in their SI prefix | None |
| `.param RV=1k` with uses `{RV}` or `'RV'` | The number is written into each value; the name is not kept | `inlined-parameter`, a warning in strict mode too |
| `.param` with an expression, or with a second value for a name | Not resolved | `unresolved-parameter` |
| A value that is not a plain number, such as `{2*RV}`, `4k7` or a resistor model name | Kept as text | `unresolved-value` |
| `PULSE(...)`, `PWL(...)`, `EXP(...)`, `SFFM(...)` | The whole text is the label | None |
| `SIN(...)` | Only the amplitude is kept | `lossy-waveform` |
| More on a source card, such as the `AC 1` in `DC 5 AC 1` | Dropped | `dropped-parameter` |
| Settings after the value or model: `IC=2`, `TC=...`, `W=... L=...`, area, `X` parameters | Dropped | `dropped-parameter` |
| Inductors coupled by `K` | One `transformer` with the turns ratio; other inductances and couplings than those the exporter writes are lost | `lossy-transformer` |
| BJT substrate node, or MOSFET bulk node other than the source | Dropped | `ignored-substrate`, `ignored-bulk` |
| `E` or `G` with `POLY`, `VALUE` or `TABLE`, and all other element types | Skipped | `unsupported-element` |
| `.ic`, `.nodeset`, `.include`, `.lib`, `.global`, and unknown directives | Dropped; files are not read | `ignored-directive` |
| `.tran`, `.ac`, `.dc`, `.op`, `.print`, `.meas`, `.options`, `.temp`, `.step` and similar | Dropped | None |
| `.control` ... `.endc` | Skipped, with commands such as `alter`. A block without `.endc` is an error (`unterminated-control`) | None |
| `.model` | Only the type is used, to choose NPN or PNP and N- or P-channel. The part keeps the model name; the model parameters are dropped | None |
| `.subckt` ... `.ends` | Only the port names are used, for the pins of the `ic` part; the body is dropped | None |

## CLI

```sh
schemd-spice export circuit.schemd --strict -o circuit.cir
schemd-spice import circuit.cir --strict -o circuit.schemd
```
