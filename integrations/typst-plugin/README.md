# schemd Typst Plugin

Render [schemd](https://github.com/schemd/core-rs) circuit and engineering diagrams natively inside [Typst](https://typst.app) via WebAssembly, with no Node.js runtime or external tools.

## Build

```sh
rustup target add wasm32-unknown-unknown
cargo build --target wasm32-unknown-unknown --release
```

## Usage in Typst

```typst
#import "lib.typ": schemd

#schemd(
  fence: `schemd standard="iec" title="RC low-pass"`.text,
  palette: "light",
  ```schemd
  source:V1 "5 V" at (80,150) #blue [type=battery]
  resistor:R1 "10 k\Omega" right-of V1 by 100 #amber
  capacitor:C1 "100 nF" below R1 by 90 #cyan [orientation=down]
  ground:G1 below C1 by 70 #slate
  V1.out -> R1.in #blue [ortho]
  R1.out -> C1.in #amber [ortho]
  C1.out -> G1.in #slate [ortho]
  V1.negative -> G1.in #slate [ortho]
  ```,
)
```
