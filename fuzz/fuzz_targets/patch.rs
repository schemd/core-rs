#![no_main]
use libfuzzer_sys::fuzz_target;
use schemd_core::{Edit, Point, parse_fence, patch_source};

fuzz_target!(|data: &[u8]| {
    let Ok(source) = std::str::from_utf8(data) else {
        return;
    };
    if source.len() > 8_192 {
        return;
    }
    let _ = parse_fence(source);
    let _ = patch_source(
        source,
        &[
            Edit::Move {
                id: "R1",
                at: Point { x: 100.0, y: 120.0 },
            },
            Edit::SetLabel {
                id: "R1",
                label: "10k",
            },
            Edit::RemoveComponent {
                id: "R2",
                remove_connections: true,
            },
        ],
    );
});
