//! Real `usvg` + `resvg` end-to-end rasterization verification for `schemd-core`.
//!
//! Kept outside the published `schemd-core` package so the core crate remains
//! 100% zero-dependency while CI verifies real pixel rendering across every
//! component kind, palette, wire marker, math label, bridge, and subcircuit.

use resvg::{tiny_skia, usvg};
use schemd_core::{
    Compiler, ComponentKind, Orientation, Palette, SchematicBuilder, SemanticColor, SourceType,
    Standard, TransformerCore, TransformerDots, compile,
};

fn assert_rasterizes(name: &str, svg: &str, resolvers: &usvg::Resolvers<'_>) {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), resolvers)
        .unwrap_or_else(|e| panic!("{name}: usvg parse failed: {e}"));
    let size = tree.size().to_int_size();
    assert!(
        size.width() > 0 && size.height() > 0,
        "{name}: non-positive rendered size {}x{}",
        size.width(),
        size.height()
    );
    let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height())
        .unwrap_or_else(|| panic!("{name}: failed to allocate {}x{} pixmap", size.width(), size.height()));
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());

    // Confirm the background + foreground strokes produced at least two distinct pixel colors.
    let pixels = pixmap.pixels();
    let first = pixels[0];
    let distinct = pixels.iter().any(|&p| p != first);
    assert!(
        distinct,
        "{name}: rasterized {}x{} pixmap is completely uniform (blank render)",
        size.width(),
        size.height()
    );
}

fn main() {
    let fonts = usvg::FontdbResolver::system();
    let resolvers = usvg::Resolvers {
        font: &fonts,
        ..Default::default()
    };

    // 1. Every one of the 115 component kinds renders cleanly in Light and Dark palettes.
    for &kind in ComponentKind::ALL {
        let src = if kind == ComponentKind::Ic {
            r#"ic:U1 "U_1" at (200,200) #cyan [left=IN1,IN2 right=OUT]"#.to_owned()
        } else {
            format!(r#"{}:C1 "V_{{\alpha}}^2" at (200,200) #amber"#, kind.as_str())
        };
        let doc = compile(&src).unwrap_or_else(|e| panic!("compile failed for {kind}: {e}"));
        for (label, palette) in [("light", Palette::Light), ("dark", Palette::Dark)] {
            let svg = doc
                .to_resvg_svg(palette)
                .unwrap_or_else(|e| panic!("to_resvg_svg failed for {kind}/{label}: {e}"));
            assert_rasterizes(&format!("{kind}/{label}"), &svg, &resolvers);
        }
    }

    // 2. Complex multi-part IEC + transformer + orthogonal bridges + wire markers + math labels.
    let mut compiler = Compiler::default();
    let ast = SchematicBuilder::new()
        .title("Isolated IEC stage")
        .standard(Standard::Iec)
        .source("V1", |c| {
            c.label(r"12 V_{\mathrm{rms}}")
                .at(80.0, 180.0)
                .color(SemanticColor::Blue)
                .source_type(SourceType::VoltageAc)
        })
        .inductor("L1", |c| {
            c.label(r"10 \mu H")
                .at(260.0, 120.0)
                .color(SemanticColor::Purple)
        })
        .transformer("T1", |c| {
            c.label("1:2")
                .at(480.0, 180.0)
                .color(SemanticColor::Cyan)
                .core(TransformerCore::Iron)
                .dots(TransformerDots::Same)
        })
        .resistor("RL", |c| {
            c.label(r"1 k\Omega")
                .at(700.0, 180.0)
                .color(SemanticColor::Emerald)
                .orientation(Orientation::Down)
        })
        .ground("G1", |c| c.at(260.0, 320.0).color(SemanticColor::Slate))
        .ground("G2", |c| c.at(590.0, 320.0).color(SemanticColor::Slate))
        .wire(("V1", "positive"), ("L1", "in"), |w| {
            w.ortho().color(SemanticColor::Blue)
        })
        .wire(("L1", "out"), ("T1", "primary-in"), |w| {
            w.ortho().color(SemanticColor::Purple)
        })
        .wire(("T1", "primary-out"), ("G1", "in"), |w| {
            w.ortho().color(SemanticColor::Slate)
        })
        .wire(("V1", "negative"), ("G1", "in"), |w| {
            w.ortho().color(SemanticColor::Slate)
        })
        .wire(("T1", "secondary-in"), ("RL", "in"), |w| {
            w.ortho().color(SemanticColor::Cyan)
        })
        .wire(("RL", "out"), ("G2", "in"), |w| {
            w.ortho().color(SemanticColor::Emerald)
        })
        .wire(("T1", "secondary-out"), ("G2", "in"), |w| {
            w.ortho().color(SemanticColor::Slate)
        })
        .build_ast();

    let doc = compiler.compile_ast(&ast, Default::default()).unwrap();
    for (name, palette) in [
        ("iec-stage/light", Palette::Light),
        ("iec-stage/dark", Palette::Dark),
        (
            "iec-stage/custom",
            Palette::Custom(&[
                ("bg", "#fdf6e3"),
                ("ink", "#073642"),
                ("muted", "#586e75"),
                ("amber", "#b58900"),
                ("blue", "#268bd2"),
                ("cyan", "#2aa198"),
                ("purple", "#6c71c4"),
                ("slate", "#657b83"),
                ("emerald", "#859900"),
                ("rose", "#dc322f"),
            ]),
        ),
    ] {
        let svg = doc.to_resvg_svg(palette).unwrap();
        assert_rasterizes(name, &svg, &resolvers);
    }

    // 3. UML arrows, open-arrows, triangles, diamonds, dashed strokes, and wire labels.
    let uml = compile(
        r#"class:A "Controller" at (140,140) #blue
class:B "Service" at (420,140) #cyan
class:C "Repo" at (420,300) #emerald
A.right -> B.left #blue [ortho marker-start=diamond marker-end=open-arrow dashed label="uses"]
B.bottom -> C.top #emerald [ortho marker-start=diamond-filled marker-end=triangle]"#,
    )
    .unwrap();
    assert_rasterizes("uml/light", &uml.to_resvg_svg(Palette::Light).unwrap(), &resolvers);
    assert_rasterizes("uml/dark", &uml.to_resvg_svg(Palette::Dark).unwrap(), &resolvers);

    println!(
        "resvg-check passed: {} component kinds x 2 palettes + complex IEC + UML rasterized cleanly",
        ComponentKind::ALL.len()
    );
}
