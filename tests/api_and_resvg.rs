use schemd_core::*;
use std::str::FromStr;

#[test]
fn all_115_component_kinds_roundtrip_and_match_registry() {
    assert_eq!(ComponentKind::ALL.len(), KINDS.len());
    assert_eq!(ComponentKind::ALL.len(), 115);
    for (&kind, &name) in ComponentKind::ALL.iter().zip(KINDS.iter()) {
        assert_eq!(kind.as_str(), name);
        assert_eq!(ComponentKind::from_str(name).unwrap(), kind);
        assert_eq!(kind.schema().kind, name);
    }
    let inductor_schema = ComponentKind::Inductor.schema();
    assert_eq!(
        inductor_schema.values_by_type("standard"),
        &[("coupled", &["ieee"][..]), ("transformer", &["ieee"][..])]
    );
    assert!(
        ComponentKind::Resistor
            .schema()
            .values_by_type("standard")
            .is_empty()
    );
}

#[test]
fn fluent_builder_and_typed_ast_roundtrip() {
    let builder = SchematicBuilder::new()
        .title("Isolated IEC Filter")
        .standard(Standard::Iec)
        .source("V1", |c| {
            c.label("12 V")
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
        .inductor("L2", |c| {
            c.label(r"4.7 \mu H")
                .at(700.0, 120.0)
                .color(SemanticColor::Amber)
                .standard(Standard::Ieee)
        })
        .resistor("RL", |c| {
            c.label(r"1 k\Omega")
                .at(860.0, 180.0)
                .color(SemanticColor::Emerald)
                .orientation(Orientation::Down)
        })
        .ground("G1", |c| {
            c.at(260.0, 310.0)
                .color(SemanticColor::Slate)
                .label_pos(LabelPosition::Bottom)
        })
        .ground("G2", |c| {
            c.at(700.0, 310.0)
                .color(SemanticColor::Slate)
                .label_pos(LabelPosition::Bottom)
        })
        .wire(("V1", "positive"), ("L1", "in"), |w| {
            w.ortho().color(SemanticColor::Blue).net("PRI_IN")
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
        .wire(("T1", "secondary-in"), ("L2", "in"), |w| {
            w.ortho().color(SemanticColor::Cyan)
        })
        .wire(("L2", "out"), ("RL", "in"), |w| {
            w.ortho().color(SemanticColor::Amber)
        })
        .wire(("RL", "out"), ("G2", "in"), |w| {
            w.ortho().color(SemanticColor::Emerald)
        })
        .wire(("T1", "secondary-out"), ("G2", "in"), |w| {
            w.ortho().color(SemanticColor::Slate)
        });

    let mut compiler = Compiler::default();
    let doc = builder.compile_into(&mut compiler).unwrap();
    assert_eq!(doc.components().len(), 7);
    assert_eq!(doc.components()[1].typed_kind(), ComponentKind::Inductor);
    assert_eq!(doc.components()[1].option("standard"), Some("iec"));
    assert_eq!(doc.components()[2].typed_kind(), ComponentKind::Transformer);
    assert_eq!(doc.components()[3].option("standard"), Some("ieee"));
    assert_eq!(doc.nets()[0].name, Some("PRI_IN"));

    // Galvanic isolation: primary-in and secondary-in are on distinct nets.
    let net_of = |id: &str, port: &str| {
        doc.nets()
            .iter()
            .position(|n| {
                n.terminals
                    .iter()
                    .any(|t| doc.components()[t.component].id == id && t.port == port)
            })
            .unwrap()
    };
    assert_ne!(net_of("T1", "primary-in"), net_of("T1", "secondary-in"));
    assert_ne!(net_of("T1", "primary-out"), net_of("T1", "secondary-out"));

    // Round-trip: Document -> typed AST -> DSL -> Document
    let ast = doc.to_ast();
    assert_eq!(ast.standard, Standard::Iec);
    assert_eq!(ast.components.len(), 7);
    assert_eq!(ast.connections.len(), 8);
    let mut compiler2 = Compiler::default();
    let doc2 = compiler2.compile_ast(&ast, Limits::default()).unwrap();
    assert_eq!(doc.document_json(), doc2.document_json());
}

#[test]
fn builder_subcircuit_compiles_cleanly() {
    let builder = SchematicBuilder::new()
        .title("Divider subcircuit")
        .subcircuit("divider", |sc| {
            sc.param("r", Some(r"10 k\Omega"))
                .component(ComponentKind::Resistor, "RT", |c| {
                    c.label("{{r}}")
                        .at(0.0, 0.0)
                        .color(SemanticColor::Amber)
                        .orientation(Orientation::Down)
                        .label_pos(LabelPosition::Left)
                })
                .component(ComponentKind::Resistor, "RB", |c| {
                    c.label("{{r}}")
                        .below("RT", Some(60.0))
                        .color(SemanticColor::Amber)
                        .orientation(Orientation::Down)
                        .label_pos(LabelPosition::Left)
                })
                .wire(("RT", "out"), ("RB", "in"), |w| {
                    w.ortho().color(SemanticColor::Amber)
                })
                .expose("in", ("RT", "in"))
                .expose("mid", ("RT", "out"))
                .expose("gnd", ("RB", "out"))
        })
        .source("V1", |c| {
            c.label("5 V")
                .at(80.0, 140.0)
                .color(SemanticColor::Blue)
                .source_type(SourceType::VoltageDc)
        })
        .instance("divider", "U1", |inst| {
            inst.at(280.0, 100.0).param("r", r"22 k\Omega")
        })
        .ground("G1", |c| c.at(280.0, 380.0).color(SemanticColor::Slate))
        .wire(("V1", "positive"), ("U1", "in"), |w| {
            w.ortho().color(SemanticColor::Blue)
        })
        .wire(("U1", "gnd"), ("G1", "in"), |w| {
            w.ortho().color(SemanticColor::Slate)
        })
        .wire(("V1", "negative"), ("G1", "in"), |w| {
            w.ortho().color(SemanticColor::Slate)
        });

    let mut compiler = Compiler::default();
    let doc = builder.compile_into(&mut compiler).unwrap();
    assert_eq!(doc.components().len(), 4);
    let rt = doc.components().iter().find(|c| c.id == "U1_RT").unwrap();
    assert_eq!(rt.label, r"22 k\Omega");
}

#[cfg(feature = "svg")]
fn assert_strict_resvg_invariants(svg: &str) {
    assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(svg.ends_with("</svg>"));
    assert!(!svg.contains("var(--"), "usvg does not support CSS var()");
    assert!(
        !svg.contains("<style"),
        "usvg output must not rely on <style>"
    );
    assert!(
        !svg.contains("style=\""),
        "usvg output must not use inline style="
    );
    assert!(
        !svg.contains("currentColor"),
        "usvg output must resolve all colors explicitly"
    );
    assert!(
        !svg.contains("<marker"),
        "usvg does not support currentColor/context-stroke in <marker>"
    );
    assert!(
        !svg.contains("<filter"),
        "usvg output avoids filter glow layers"
    );
    assert!(!svg.contains("<script"));
    assert!(!svg.contains("<foreignObject"));
    assert!(
        !svg.contains("em\""),
        "tspan dy should use numeric user units"
    );
    assert!(
        !svg.contains("%\""),
        "tspan font-size should use numeric user units"
    );
}

#[cfg(feature = "svg")]
#[test]
fn resvg_compatibility_across_palettes_markers_math_and_all_kinds() {
    let builder = SchematicBuilder::new()
        .title("resvg & usvg verification")
        .standard(Standard::Iec)
        .source("V1", |c| {
            c.label(r"V_{\text{in}}")
                .at(80.0, 160.0)
                .color(SemanticColor::Blue)
                .source_type(SourceType::VoltageAc)
        })
        .inductor("L1", |c| {
            c.label(r"10\,\mu\text{H}")
                .at(260.0, 100.0)
                .color(SemanticColor::Purple)
        })
        .transformer("T1", |c| {
            c.label("1:2")
                .at(480.0, 160.0)
                .color(SemanticColor::Cyan)
                .core(TransformerCore::Iron)
                .dots(TransformerDots::Opposite)
        })
        .resistor("R1", |c| {
            c.label(r"4.7\,\text{k}\Omega")
                .at(700.0, 160.0)
                .color(SemanticColor::Amber)
                .orientation(Orientation::Down)
        })
        .wire(("V1", "positive"), ("L1", "in"), |w| {
            w.ortho()
                .color(SemanticColor::Blue)
                .marker_end(Marker::Arrow)
                .label(r"I_1^2")
        })
        .wire(("L1", "out"), ("T1", "primary-in"), |w| {
            w.ortho()
                .color(SemanticColor::Purple)
                .marker_start(Marker::Dot)
                .marker_end(Marker::OpenArrow)
        })
        .wire(("T1", "secondary-in"), ("R1", "in"), |w| {
            w.ortho()
                .color(SemanticColor::Emerald)
                .dashed()
                .marker_start(Marker::DiamondFilled)
                .marker_end(Marker::Triangle)
        });

    let light = builder.to_resvg_svg(Palette::Light).unwrap();
    assert_strict_resvg_invariants(&light);
    assert!(light.contains("#faf8f4"));
    assert!(light.contains("#1d4ed8"));
    assert!(light.contains("#6d28d9"));

    let dark = builder.to_resvg_svg(Palette::Dark).unwrap();
    assert_strict_resvg_invariants(&dark);
    assert!(dark.contains("#12171d"));
    assert!(dark.contains("#63d98a"));

    let custom_entries = [
        ("surface", "#ffffff"),
        ("ink", "#111111"),
        ("blue", "#0044cc"),
        ("amber", "#cc6600"),
    ];
    let custom = builder
        .to_resvg_svg(Palette::Custom(&custom_entries))
        .unwrap();
    assert_strict_resvg_invariants(&custom);
    assert!(custom.contains("#0044cc"));

    // Verify every single one of the 115 component kinds renders strictly resvg-compatible SVG.
    for &kind in ComponentKind::ALL {
        let b = SchematicBuilder::new().component(kind, "X1", |c| {
            let c = c.at(200.0, 200.0).color(SemanticColor::Emerald);
            if kind == ComponentKind::Ic {
                c.ic_pins("left", &["A", "B"]).ic_pins("right", &["Y"])
            } else {
                c
            }
        });
        let svg = b.to_resvg_svg(Palette::Light).unwrap();
        assert_strict_resvg_invariants(&svg);
    }

    // Also verify core-compatible standalone + palette render mode.
    let csp = builder
        .render(RenderOptions {
            standalone: true,
            palette: Some(Palette::Dark),
            ..Default::default()
        })
        .unwrap();
    assert!(csp.starts_with("<svg"));
    assert!(!csp.contains("<figure"));
    assert!(!csp.contains("<style"));
    assert!(csp.contains("#12171d"));
    assert!(csp.contains("#63d98a"));
}

#[test]
fn rich_diagnostics_spans_hints_multi_error_and_label_overlaps() {
    // 1. Typo in component kind
    let src1 = "resister:R1 \"10k\" at (100, 100) #amber";
    let err1 = compile(src1).unwrap_err();
    assert_eq!(err1.code, Code::Reference);
    assert_eq!(err1.subcode, Subcode::UnknownKind);
    assert_eq!(err1.line, 1);
    assert_eq!(err1.column, Some(1));
    assert_eq!(err1.end_column, Some(9));
    assert!(err1.hint.as_deref().unwrap().contains("resistor"));
    let report = err1.render_report(src1);
    assert!(report.contains("error[reference/unknown-kind]"));
    assert!(report.contains("--> line 1:1"));
    assert!(report.contains("^^^^^^^^"));
    assert!(report.contains("= hint: did you mean 'resistor'?"));

    // 2. Unknown port with valid ports + closest match
    let src2 = "resistor:R1 at (100, 100) #amber\nresistor:R2 at (300, 100) #amber\nR1.outt -> R2.in #blue [ortho]";
    let err2 = compile(src2).unwrap_err();
    assert_eq!(err2.code, Code::Reference);
    assert_eq!(err2.subcode, Subcode::InvalidPort);
    assert!(
        err2.hint
            .as_deref()
            .unwrap()
            .contains("did you mean 'out'?")
    );
    assert!(err2.hint.as_deref().unwrap().contains("in, out"));

    // 3. Coupled inductor rejecting standard=iec
    let src3 = "inductor:L1 at (100, 100) #purple [type=coupled standard=iec]";
    let err3 = compile(src3).unwrap_err();
    assert_eq!(err3.code, Code::Option);
    assert_eq!(err3.subcode, Subcode::MalformedOption);
    assert!(
        err3.hint
            .as_deref()
            .unwrap()
            .contains("only fixed inductors accept standard=iec")
    );

    // 4. Multi-error diagnose() collects all per-line errors in one pass
    let multi = "\
resister:R1 at (100, 100) #amber
resistor:R2 at (300, 100) #amber [standrad=iec]
resistor:R3 at (500, 100) #amber
R3.badport -> R99.in #blue [ortho]";
    let errors = diagnose(multi, Options::default());
    assert!(
        errors.len() >= 4,
        "expected >=4 diagnostics, got {errors:?}"
    );
    assert!(errors.iter().any(|e| e.subcode == Subcode::UnknownKind));
    assert!(errors.iter().any(|e| e.subcode == Subcode::MalformedOption));
    assert!(errors.iter().any(|e| e.subcode == Subcode::InvalidPort));
    assert!(
        errors
            .iter()
            .any(|e| e.subcode == Subcode::UnknownComponent)
    );
    let rendered = render_diagnostics(multi, &errors);
    assert!(rendered.contains("error[reference/unknown-kind]"));
    assert!(rendered.contains("error[option/malformed-option]"));

    // 5. Label overlap detection suggests a clear label-pos
    let crowded = "\
resistor:R1 \"VeryLongLabelName\" at (200, 200) #amber
resistor:R2 \"VeryLongLabelName\" at (200, 240) #amber";
    let doc = compile(crowded).unwrap();
    let overlaps = doc.check_label_overlaps();
    assert!(!overlaps.is_empty());
    assert!(overlaps.iter().any(|o| o.suggested_label_pos.is_some()));
}

#[test]
fn from_str_and_try_from_traits_roundtrip() {
    assert_eq!(Standard::try_from("iec").unwrap(), Standard::Iec);
    assert_eq!(Standard::try_from("ieee").unwrap(), Standard::Ieee);
    assert!(Standard::try_from("ansi").is_err());

    assert_eq!(Labels::try_from("both").unwrap(), Labels::Both);
    assert_eq!(Labels::try_from("id").unwrap(), Labels::Id);
    assert_eq!(Labels::try_from("value").unwrap(), Labels::Value);
    assert_eq!(Labels::try_from("none").unwrap(), Labels::None);
    assert!(Labels::try_from("all").is_err());

    assert_eq!(Curve::try_from("ortho").unwrap(), Curve::Ortho);
    assert_eq!(Curve::try_from("bezier").unwrap(), Curve::Bezier);
    assert_eq!(Curve::try_from("line").unwrap(), Curve::Line);
    assert!(Curve::try_from("spline").is_err());

    assert_eq!(
        Color::try_from("#amber").unwrap(),
        Color::Semantic(SemanticColor::Amber)
    );
    assert_eq!(
        Color::try_from("#1d4ed8").unwrap(),
        Color::Css("#1d4ed8".to_owned())
    );
    assert_eq!(
        ComponentKind::try_from("transformer").unwrap(),
        ComponentKind::Transformer
    );
}

#[cfg(feature = "svg")]
#[test]
fn resvg_renders_short_uml_rows_and_counted_symbols() {
    let source = r#"
class:C1 "A" at (140, 140) #blue [attributes="x" operations="f()"]
and:G1 "AND" at (360, 140) #blue [inputs=3 standard=iec]
controlled:U1 at (540, 140) #amber [controls=1 targets=2 operator="X"]
mux:M1 "MUX" at (740, 140) #cyan [inputs=3 outputs=2]
"#;
    let doc = compile(source).unwrap();
    let resvg = doc.to_resvg_svg(Palette::Light).unwrap();
    assert_strict_resvg_invariants(&resvg);
    assert!(resvg.contains(">x</text>"), "short UML attribute missing");
    assert!(resvg.contains(">f()</text>"), "short UML operation missing");
    assert!(resvg.contains(">&amp;</text>"), "IEC gate symbol missing");
    assert_eq!(
        resvg.matches(">X</text>").count(),
        2,
        "controlled operator should label each target"
    );
    assert!(resvg.contains(">MUX</text>"), "mux label missing");
    let plain = doc.to_svg().unwrap();
    assert!(plain.contains(">x</text>") && plain.contains(">f()</text>"));
}

#[test]
fn adversarial_inputs_never_panic() {
    let corpus = [
        "",
        "   \n\t\r\n",
        "// only comment",
        "resistor:R1 \"unterminated",
        "subcircuit A {\n  A:X at (0,0)\n}\nA:Y at (0,0)",
        "subcircuit A [x=1] {\n  resistor:R1 \"{{x}}\" at (0,0) #amber\n}\nA:U1 at (1e308, -1e308)",
        "resistor:R1 at (NaN, inf) #amber",
        "resistor:R1 right-of R2 by -50 #amber\nresistor:R2 right-of R1 #amber",
        "R1.out -> -> -> #blue [width=99999999999999999999999]",
        "ic:U1 at (100,100) #cyan [left=,,,,,,,,,,,,,,,,,,,,]",
        "resistor:R1 \"\\Omega_{a^{b_{c}}}\" at (100,100) #rgb(999,999,999)",
        "resistor:R1 at (100,100) #amber [type=fixed type=variable]",
    ];
    let mut compiler = Compiler::default();
    for &sample in &corpus {
        let _ = compile(sample);
        let _ = compiler.compile(sample);
        let errs = compiler.diagnose(sample, Options::default());
        let _ = render_diagnostics(sample, &errs);
        let _ = parse_fence(sample);
        let _ = patch_source(sample, &[]);
        #[cfg(feature = "svg")]
        {
            let _ = parse_schematic_svg(sample);
        }
    }
}

#[cfg(feature = "svg")]
#[test]
fn resized_uml_faces_and_quantum_targets_keep_their_geometry() {
    let doc = compile(
        r#"
device:D "Service" at (180,150) #blue [width=160 height=100]
package:P "Pkg" at (460,150) #blue [width=160 height=100]
controlled:U at (720,150) #blue [targets=2 operator="X" orientation=down]
cphase:C at (920,150) #blue
controlled:S at (1090,150) #blue [targets=2 operator="SWAP" orientation=up]
"#,
    )
    .unwrap();
    let compact = doc.to_resvg_svg(Palette::Light).unwrap();
    assert_strict_resvg_invariants(&compact);
    for svg in [compact, doc.to_svg().unwrap()] {
        assert!(svg.contains("M-80 -40l12-10H80V40l-12 10H-80Z"));
        assert!(svg.contains("M-80 -50H0v12H80V50H-80Z"));
        assert_eq!(svg.matches(">X</text>").count(), 2);
        assert_eq!(svg.matches(">P</text>").count(), 1);
        assert_eq!(svg.matches(">SWAP</text>").count(), 2);
        assert!(svg.contains(r#"transform="rotate(90)""#));
        assert!(svg.contains("M -42 9 H -7 M 7 9 H 42"));
        assert!(svg.contains(r#"x="-6" y="9""#));
        assert!(svg.contains("M -42 0 H -24 M 24 0 H 42"));
    }
}

#[cfg(feature = "svg")]
#[test]
fn sized_uml_uses_literal_labels_and_numeric_script_offsets_in_resvg() {
    let doc = compile(
        r#"
class:C "VAL & X_1" at (200,150) #blue [width=180 attributes="a_2" operations="f()"]
node:N "Box" at (500,150) #blue
note:T "Memo" at (680,150) #blue
"#,
    )
    .unwrap();
    let svg = doc.to_resvg_svg(Palette::Dark).unwrap();
    assert_strict_resvg_invariants(&svg);
    assert!(svg.contains(">VAL &amp; X<tspan"));
    assert!(svg.contains(">a<tspan"));
    assert!(svg.contains(">f()</text>"));
    assert!(svg.contains(">Box</text>"));
    assert!(svg.contains("M -48 -32 H 34 L 48 -18 V 32"));
    assert!(!svg.contains("@3"));
}

#[cfg(feature = "svg")]
#[test]
fn fitted_control_between_two_targets_keeps_both_operators() {
    let doc = compile(
        r#"
prepare:A at (80, 200) #blue
prepare:B at (80, 300) #blue
prepare:C at (80, 100) #blue
controlled:G at (300, 200) #purple [fit=wires targets=2 operator="Ry" control=negative]
A.out -> G.in1 #blue [ortho]
B.out -> G.in2 #blue [ortho]
C.out -> G.in3 #blue [ortho]
"#,
    )
    .unwrap();
    for svg in [
        doc.to_resvg_svg(Palette::Light).unwrap(),
        doc.to_svg().unwrap(),
    ] {
        assert!(svg.contains("M0 -93V-5"));
        assert!(svg.contains("M0 5V93"));
        assert!(svg.contains(r#"x="0" y="-96.5""#));
        assert!(svg.contains(r#"x="0" y="103.5""#));
        assert_eq!(svg.matches(">Ry</text>").count(), 2);
    }
}

#[cfg(feature = "svg")]
#[test]
fn transistors_can_omit_only_their_circle() {
    const RING: &str = r#"r="30""#;
    let circles = |svg: &str| svg.matches(RING).count();
    for name in TransistorType::ALL.iter().map(|t| t.as_str()) {
        for orientation in ["right", "down", "left", "up"] {
            let source = |option: &str| {
                format!(
                    "transistor:Q at (200,200) #blue [type={name}{option} orientation={orientation}]\n\
                     testpoint:T at (400,330) #blue\nQ.e -> T.node #blue [ortho]"
                )
            };
            let (normal, circle, bare) = (
                source(""),
                source(" enclosure=circle"),
                source(" enclosure=none"),
            );
            let [normal, circle, bare] = [&normal, &circle, &bare].map(|s| compile(s).unwrap());
            assert_eq!(circle.to_svg().unwrap(), normal.to_svg().unwrap());
            assert_eq!(circle.document_json(), normal.document_json());
            assert!(!normal.document_json().contains("enclosure"));
            assert!(bare.document_json().contains(r#""enclosure":"none""#));

            let resvg = |d: &Document<'_>| d.to_resvg_svg(Palette::Light).unwrap();
            assert_eq!(
                (
                    circles(&normal.to_svg().unwrap()),
                    circles(&bare.to_svg().unwrap())
                ),
                (1, 0)
            );
            assert_eq!((circles(&resvg(&normal)), circles(&resvg(&bare))), (1, 0));
            assert_strict_resvg_invariants(&resvg(&bare));

            let (a, b) = (&normal.components()[0], &bare.components()[0]);
            for pin in ["b", "c", "e"] {
                assert_eq!(a.port(pin), b.port(pin), "{name} {orientation} {pin}");
            }
            assert_eq!(normal.wires()[0].points, bare.wires()[0].points);
            assert!(
                !circle.components()[0]
                    .declaration(Standard::Ieee)
                    .contains("enclosure")
            );
            let declaration = b.declaration(Standard::Ieee);
            assert!(declaration.contains("enclosure=none"), "{declaration}");
            compile(&declaration).unwrap();
        }
    }
    assert!(compile("transistor:Q at (200,200) #blue [enclosure=square]").is_err());
    assert!(compile("diode:D at (200,200) #blue [enclosure=none]").is_err());
}

#[cfg(feature = "svg")]
#[test]
fn the_builder_and_one_sheet_accept_both_enclosures() {
    let builder = SchematicBuilder::new()
        .transistor("Q1", |c| {
            c.at(120.0, 120.0)
                .color(SemanticColor::Blue)
                .transistor_type(TransistorType::Nmos)
                .enclosure(TransistorEnclosure::None)
        })
        .transistor("Q2", |c| {
            c.at(320.0, 120.0)
                .color(SemanticColor::Blue)
                .transistor_type(TransistorType::Nmos)
        });
    let source = builder.to_dsl();
    assert!(source.contains("enclosure=none"), "{source}");
    let doc = compile(&source).unwrap();
    let svg = doc.render(RenderOptions::default()).unwrap();
    assert_eq!(svg.matches(r#"r="30""#).count(), 1);
    for key in [
        r#"symbol-transistor-nmos">"#,
        r#"symbol-transistor-nmos-none">"#,
    ] {
        assert_eq!(svg.matches(key).count(), 1, "{key}");
    }
}

#[cfg(feature = "svg")]
#[test]
fn symbol_text_takes_its_colour_from_a_group() {
    let doc = compile(
        "and:G at (100,100) #blue [standard=iec]\nmeter:M at (250,100) #amber [type=voltmeter]\n\
         mux:X at (400,100) #cyan\ncontrolled:U at (550,100) #purple [operator=\"Ry\"]",
    )
    .unwrap();
    let svg = doc.render(RenderOptions::default()).unwrap();
    assert_eq!(
        svg.matches(r#"<text class="schematic-gate-symbol""#)
            .count(),
        4
    );
    for text in svg.split("<text ").skip(1) {
        let tag = text.split('>').next().unwrap();
        assert!(!tag.contains("schematic-token"), "{tag}");
    }
}

#[cfg(feature = "svg")]
#[test]
fn one_glyph_operators_stay_upright_and_one_wire_marks_keep_their_height() {
    let both = |source: &str| {
        let doc = compile(source).unwrap();
        [
            doc.render(RenderOptions::default()).unwrap(),
            doc.to_resvg_svg(Palette::Light).unwrap(),
        ]
    };
    for orientation in ["down", "up"] {
        for (name, turned) in [
            ("X", false),
            ("θ", false),
            (r"\theta", false),
            ("𝑈", false),
            ("U^2", true),
            ("Ry", true),
        ] {
            let source = format!(
                "controlled:G at (200,200) #blue [operator=\"{name}\" orientation={orientation}]"
            );
            for svg in both(&source) {
                assert_eq!(
                    svg.contains(r#"transform="rotate(90)"><text"#),
                    turned,
                    "{name} {orientation}"
                );
            }
        }
    }
    for (kind, mark) in [("delay", r#"height="30""#), ("barrier", "M 0 -16 V 16")] {
        for fit in ["", " fit=wires"] {
            let source = format!(
                "testpoint:A at (60,200) #blue\n{kind}:D at (200,200) #blue [wires=1{fit}]\n\
                 A.node -> D.in1 #blue [ortho]"
            );
            for svg in both(&source) {
                assert!(svg.contains(mark), "{kind}{fit}: {svg}");
            }
        }
    }
}
