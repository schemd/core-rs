# schemd-core

A native Rust compiler for [schemd](https://github.com/schemd/core) diagrams. The compiler returns a validated document with components, canonical terminals, nets, source lines, routed wires and a sheet. SVG output is optional. The library and CLI have no runtime or build dependencies beyond Rust's standard library. Tests use `serde_json`.

This is the initial Rust implementation, version 0.1.0. It targets the **1.9.0 semantic contract**. The Rust and TypeScript packages have independent version numbers.

## Use the library

Add the crate directly from GitHub with `cargo add schemd-core --git https://github.com/schemd/core-rs.git`. For a local checkout, use `cargo add --path ../core-rs` and adjust the path to your clone. To exclude the SVG writer and symbol artwork, add `--no-default-features`.

```rust
use schemd_core::{Compiler, parse_fence};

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
let svg = doc.to_svg()?;
# Ok::<(), schemd_core::Error>(())
```

Use `Compiler` for arbitrary documents. Its scratch buffer holds expanded subcircuits, so drop the document before reusing that compiler. The free `compile` and `compile_with` functions skip expansion and return `Code::Unsupported` when they encounter a subcircuit definition. Flat documents borrow IDs, labels and option values from the source. Independent compilers can run concurrently.

Each `Terminal` stores the component's index in `doc.components()` and the canonical pin name. Net order follows first use. A named net can join disconnected wire segments. Each UML relationship has a separate unnamed net. A port that has no wire is available through `component.ports()`. Call `doc.audit()` to check for shorted supplies, multiple drivers, duplicate edges, isolated parts and disconnected groups.

`render_into(&mut String)` reuses an allocation and clears it on overflow. Set `Options::limits` for the host's input, part, wire, terminal, placement, geometry and output budgets. Source length is in UTF-16 code units for compatibility with JavaScript. Output size is in UTF-8 bytes. Nested blocks are capped at 32 levels. Treat the limits as resource controls and enforce an external deadline when handling untrusted jobs.

## Use the CLI

```sh
cargo build --locked --profile small --features cli
printf '%s\n' 'resistor:R1 "10 k" at (120,100) #amber' |
  target/small/schemd --fence 'schemd title="R1"' > resistor.svg
target/small/schemd --check < circuit.schemd
```

Pass raw declarations on standard input. The CLI writes a standalone SVG or, with `--check`, validates without rendering. Diagnostics go to standard error. Line numbers start at one.

## Compatibility

The crate checks the 19 semantic vectors and 285 terminal examples in the pinned [format 1 contract](https://github.com/schemd/core/blob/v1.9.0/docs/contract.md). The registry includes 115 component kinds, with static geometry and artwork generated for 205 option combinations. Custom pin lists, wire fitting, variable arity and relative placements are resolved in Rust.

These tests cover the sampled options, canonical connectivity and specified error categories. They do not certify exact rendering. The Rust router tries bounded orthogonal detours and does not implement the reference router's full congestion or rip-up and retry logic. It bridges clear orthogonal crossings. Mixed-curve crossings and crowded channels can differ. Draft placement, text measurement, dynamic symbols and some geometry diagnostics can differ. The standalone SVG differs from TypeScript's HTML figure. Editor features such as formatting, decompilation and multi-error recovery are outside this crate's current API. Do not publish a matching website geometry or SVG digest based on semantic results.

## Verify a checkout

```sh
cargo test --locked --no-default-features
SCHEMD_REPORT=target/semantic-report.json cargo test --locked --all-features
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo bench --locked --bench compile
cargo build --locked --profile small --features cli
python3 tools/check.py target/small/schemd
cargo package --locked
python3 tools/size.py
```

The benchmark reports median time per document across seven batches for chains of 4, 100 and 1,000 resistors with orthogonal wires. It measures compile and buffered rendering separately. The 300 KiB unpacked budget includes the pinned contract, tests and benchmark. A statically linked CLI includes the Rust runtime and is measured separately.

## Update the reference

The checked-in files build without Node, network access or a sibling checkout. To change the reference, build the trusted TypeScript core and produce its contract in `../core/artifacts`. Check the contract against the release checksum before changing the pinned digest in `tools/sync.mjs`. Run `node tools/sync.mjs`, review the generated tables and fixture diff, and rerun the checks. The generator probes the reference compiler for component geometry and symbol paths. Cargo never executes it.

With sibling core and web checkouts, `node tools/compare.mjs` exercises the separate workspace test. It compares component IDs, kinds, ordered pins, wire endpoints and net membership against the TypeScript compiler. Pass a documentation directory as the first argument to test another locale. For an XML smoke test, pass that directory as the second argument to `tools/check.py`.

MIT licensed. Generated symbol geometry and schema come from schemd core under the same license.
