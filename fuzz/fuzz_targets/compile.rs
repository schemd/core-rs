#![no_main]
use libfuzzer_sys::fuzz_target;
use schemd_core::{Compiler, Limits, Mode, Options, Palette, RenderOptions};

fn fuzz_limits() -> Limits {
    Limits {
        source_characters: 8_192,
        components: 128,
        connections: 256,
        placement_depth: 16,
        svg_output_bytes: 262_144,
        work: 50_000,
        wire_crossings: 256,
        terminals: 512,
        annotations: 64,
    }
}

fuzz_target!(|data: &[u8]| {
    let Ok(source) = std::str::from_utf8(data) else {
        return;
    };
    let opts = Options {
        limits: fuzz_limits(),
        ..Default::default()
    };
    let mut compiler = Compiler::default();
    if let Ok(doc) = compiler.compile_with(source, opts) {
        let _ = doc.to_resvg_svg(Palette::Light);
        let _ = doc.render(RenderOptions {
            mode: Mode::Full,
            ..Default::default()
        });
        let _ = doc.snapshot();
        let _ = doc.format();
        let _ = doc.describe();
        let _ = doc.audit();
        let _ = doc.check_label_overlaps();
        let ast = doc.to_ast();
        let _ = ast.to_dsl();
    }
});
