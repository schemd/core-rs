#![no_main]
use libfuzzer_sys::fuzz_target;
use schemd_core::{Compiler, Limits, Options, render_diagnostics};

fuzz_target!(|data: &[u8]| {
    let Ok(source) = std::str::from_utf8(data) else {
        return;
    };
    let opts = Options {
        limits: Limits {
            source_characters: 8_192,
            components: 128,
            connections: 256,
            placement_depth: 16,
            svg_output_bytes: 262_144,
            work: 50_000,
            wire_crossings: 256,
            terminals: 512,
            annotations: 64,
        },
        ..Default::default()
    };
    let mut compiler = Compiler::default();
    let errors = compiler.diagnose(source, opts);
    let _ = render_diagnostics(source, &errors);
});
