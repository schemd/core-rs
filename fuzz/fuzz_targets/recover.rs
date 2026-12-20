#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(svg) = std::str::from_utf8(data) else {
        return;
    };
    if svg.len() > 65_536 {
        return;
    }
    let _ = schemd_core::parse_schematic_svg(svg);
});
