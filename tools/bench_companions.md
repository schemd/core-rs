# Measuring the KiCad and SPICE converters

Each companion has its own Cargo workspace. Run these commands from the repository
root with the same Rust toolchain for both revisions. Replace `12a3386` to compare
against a different revision.

```sh
set -eu
work=$(mktemp -d)
mkdir "$work/base" "$work/before" "$work/after"
git archive 12a3386 | tar -x -C "$work/base"
for name in schemd-kicad schemd-spice; do
    crate=crates/$name
    cargo build --release --features cli --manifest-path "$work/base/$crate/Cargo.toml"
    cargo build --release --features cli --manifest-path "$crate/Cargo.toml"
    cp "$work/base/$crate/target/release/$name" "$work/before/"
    cp "$crate/target/release/$name" "$work/after/"
done
python3 tools/bench_companions.py "$work/before" "$work/after" --runs 5
```

The script warms each executable with `--version`, then alternates the two builds.
It times complete CLI invocations, including process startup, I/O, and the default
topology check on import. It compares stdout and stderr byte for byte on every run
and stops on any unsuccessful conversion. Timings are medians.

The default cases use 1,000 resistors. Add `--large` for a 32,000-symbol sheet,
4,000 hierarchical SPICE references and 8,000 case variants. Add `--stress` for
96,000 symbols, 6,000 hierarchical references and 16,000 case variants. The
largest comparisons can take several minutes. KiCad inputs use short wires
between pairs, with a wider grid for the largest sheet. The SPICE scaling cases
deliberately exercise suffix allocation when distinct IDs normalize to the same
name. Ordinary decks with unique IDs should see much smaller gains.

## Build sizes

Use `--release` for the speed comparisons. The optional `small` profile targets
CLI size using full LTO. The `compact` profile targets standalone library archives
and omits embedded LTO bitcode. Both size profiles optimize for space and abort
on panic. They can run slower than release. Applications depending on either
crate choose their own profiles at their workspace root.

```sh
for name in schemd-kicad schemd-spice; do
    crate=crates/$name
    cargo build --profile small --features cli --manifest-path "$crate/Cargo.toml"
    cargo build --profile compact --features cli --lib --manifest-path "$crate/Cargo.toml"
    wc -c "$work/before/$name" "$work/after/$name" "$crate/target/small/$name"
    wc -c "$work/base/$crate"/target/release/libschemd_*.rlib \
          "$crate"/target/release/libschemd_*.rlib "$crate"/target/compact/libschemd_*.rlib
done
```

An `.rlib` is an intermediate Rust archive. It excludes linked dependencies.
Measure the final CLI and the source package from `cargo package` separately.
