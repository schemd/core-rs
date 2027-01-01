//! Directed voltage and current references.
use schemd_core::*;

const LOOP: &str = "source:V1 \"5 V\" at (120,300) #blue [type=battery orientation=up]
resistor:R1 \"1 k\" at (300,160) #amber
resistor:R2 \"2 k\" at (480,300) #amber [orientation=down]
V1.out -> R1.in #blue [ortho]
R1.out -> R2.in #blue [ortho]
R2.out -> V1.in #slate [ortho]";

fn with(lines: &str) -> String {
    format!("{LOOP}\n{lines}")
}
fn refused(line: &str) -> Error {
    let source = with(line);
    let error = compile(&source).unwrap_err();
    assert_eq!(
        diagnose(&source, Options::default()),
        std::slice::from_ref(&error)
    );
    error
}

#[test]
fn references_leave_the_circuit_unchanged() {
    let source = with(
        "voltage \"V_R\" across R1.l -> R1.r #rose [side=top style=signs]\ncurrent \"I\" along R2.in -> R1.out [pos=before]\ncurrent along R1.in -> R1.out",
    );
    let doc = compile(&source).unwrap();
    let plain = compile(LOOP).unwrap();
    assert_eq!(doc.nets().len(), plain.nets().len());
    assert_eq!(doc.audit(), plain.audit());
    assert_eq!(
        doc.snapshot().lines().nth(2),
        plain.snapshot().lines().nth(2)
    );

    let [voltage, branch, part] = doc.annotations() else {
        panic!("three references")
    };
    assert_eq!(voltage.quantity, Quantity::Voltage(AnnotationStyle::Signs));
    assert_eq!((voltage.from.port, voltage.to.port), ("in", "out"));
    assert_eq!(
        (voltage.label, voltage.color, voltage.line),
        ("V_R", "#rose", 7)
    );
    assert_eq!(voltage.mark.side, AnnotationSide::Top);
    assert!(voltage.mark.start.x < voltage.mark.end.x);
    assert_eq!((branch.wire, part.wire), (Some(1), None));
    // The wire runs from R1 to R2, and this current runs back along it.
    assert!(branch.mark.start.y > branch.mark.end.y);
    assert_ne!(part.mark.side, AnnotationSide::Auto);
    assert_eq!(
        doc.describe().annotations,
        [
            "Voltage VR is positive at R1.in and negative at R1.out.",
            "Current I points from R2.in to R1.out.",
            "Current points from R1.in to R1.out."
        ]
    );
    assert!(
        doc.describe()
            .text
            .ends_with("Current points from R1.in to R1.out.")
    );
    assert!(plain.describe().annotations.is_empty());
    assert!(!plain.document_json().contains("annotations"));
}

#[test]
fn a_voltage_arrow_points_at_the_positive_terminal() {
    let source = with("voltage across R1.in -> R1.out");
    let doc = compile(&source).unwrap();
    let mark = &doc.annotations()[0].mark;
    assert!(mark.end.x < mark.start.x);
}

#[test]
fn each_mistake_has_its_own_code() {
    use Subcode::*;
    for (line, code, subcode) in [
        ("voltage along R1.in -> R1.out", Code::Syntax, InvalidSource),
        (
            "current across R1.in -> R1.out",
            Code::Syntax,
            InvalidSource,
        ),
        ("voltage R1.in -> R1.out", Code::Syntax, InvalidSource),
        (
            "voltage \"\" across R1.in -> R1.out",
            Code::Option,
            MalformedOption,
        ),
        (
            "voltage across R1.in -> R1.out [pos=mid]",
            Code::Option,
            MalformedOption,
        ),
        (
            "current along R1.in -> R1.out [side=up]",
            Code::Option,
            MalformedOption,
        ),
        (
            "voltage across R1.in -> R1.out nope!",
            Code::Option,
            InvalidColor,
        ),
        (
            "voltage across R9.in -> R1.out",
            Code::Reference,
            UnknownComponent,
        ),
        (
            "voltage across R1.top -> R1.out",
            Code::Reference,
            InvalidPort,
        ),
        (
            "voltage across R1.in -> R1.l",
            Code::Reference,
            SelfAnnotation,
        ),
        (
            "current along V1.out -> R2.in",
            Code::Reference,
            MissingCurrentBranch,
        ),
        (
            "voltage across R1.in -> R1.out [side=left]",
            Code::Geometry,
            Other,
        ),
    ] {
        let e = refused(line);
        assert_eq!(
            (e.code, e.subcode, e.line),
            (code, subcode, 7),
            "{line}: {e}"
        );
    }
    let hint = refused("current along R1.in -> R1.out [pos=begin]").hint;
    assert_eq!(hint.as_deref(), Some("valid values: before, mid, after"));
}

#[test]
fn ambiguous_and_repeated_references_are_refused() {
    let double = with("R1.out -> R2.in #blue [bezier]\ncurrent along R1.out -> R2.in");
    let e = compile(&double).unwrap_err();
    assert_eq!(
        (e.code, e.subcode, e.line),
        (Code::Topology, Subcode::AmbiguousCurrentBranch, 8)
    );

    // Before one end of a branch is after the other end.
    let repeated = with(
        "current along R1.out -> R2.in [pos=before]\ncurrent along R2.in -> R1.out [pos=after]",
    );
    let e = compile(&repeated).unwrap_err();
    assert_eq!((e.subcode, e.line), (Subcode::CompetingAnnotation, 8));
    assert!(compile(&repeated.replace("pos=after", "pos=before")).is_ok());
}

#[test]
fn diagnosis_reports_every_reference() {
    let source = with("voltage across R1.in -> R1.in\ncurrent along V1.out -> R2.in");
    let lines: Vec<_> = diagnose(&source, Options::default())
        .iter()
        .map(|e| e.line)
        .collect();
    assert_eq!(lines, [7, 8]);
}

#[test]
fn limits_and_sheet_bounds_apply() {
    let source = with("voltage across R1.in -> R1.out\ncurrent along R1.in -> R1.out");
    let mut o = Options::default();
    o.limits.annotations = 1;
    let e = compile_with(&source, o).unwrap_err();
    assert_eq!(
        (e.code, e.subcode, e.line),
        (Code::Limit, Subcode::AnnotationLimit, 8)
    );

    let high = "resistor:R1 at (100,40) #amber\nvoltage across R1.in -> R1.out [side=top]";
    let fixed = Options {
        bounds: Some((400, 200)),
        ..Options::default()
    };
    assert_eq!(compile_with(high, fixed).unwrap_err().code, Code::Geometry);
    let below = high.replace(" [side=top]", "");
    let doc = compile_with(&below, fixed).unwrap();
    assert_eq!(doc.annotations()[0].mark.side, AnnotationSide::Bottom);
}

#[test]
fn an_automatic_sheet_contains_every_reference() {
    let source = "resistor:R1 at (100,100) #amber\nvoltage \"a reference with a rather long label\" across R1.in -> R1.out";
    let doc = compile(source).unwrap();
    let (s, r) = (doc.sheet(), doc.annotations()[0].mark.rect);
    assert!(r.l >= s.x && r.r <= s.x + s.width && r.t >= s.y && r.b <= s.y + s.height);
    assert!(
        s.width
            > compile(source.lines().next().unwrap())
                .unwrap()
                .sheet()
                .width
    );
}

#[test]
fn formatting_and_the_ast_keep_every_field() {
    let source = with(
        "\nvoltage across R1.in -> R1.out\nvoltage \"V_2\" across R2.in -> R2.out #blue [side=right style=signs]\ncurrent \"I\" along V1.out -> R1.in hsl(20 50% 40%) [pos=after]",
    );
    let doc = compile(&source).unwrap();
    let text = doc.format();
    assert!(text.ends_with(
        "\n\nvoltage across R1.in -> R1.out\nvoltage \"V_2\" across R2.in -> R2.out #blue [side=right style=signs]\ncurrent \"I\" along V1.positive -> R1.in hsl(20 50% 40%) [pos=after]\n"
    ), "{text}");
    assert_eq!(compile(&text).unwrap().format(), text);
    let ast = doc.to_ast();
    let mut compiler = Compiler::default();
    let again = compiler.compile_ast(&ast, Limits::default()).unwrap();
    assert_eq!(again.format(), text);
}

#[test]
fn the_builder_writes_references() {
    let builder = SchematicBuilder::new()
        .resistor("R1", |c| c.at(100., 100.))
        .resistor("R2", |c| c.at(300., 100.))
        .wire(("R1", "out"), ("R2", "in"), |w| w.ortho())
        .voltage(("R1", "in"), ("R1", "out"), |v| {
            v.label("V_1")
                .side(AnnotationSide::Top)
                .style(AnnotationStyle::Signs)
        })
        .current(("R1", "out"), ("R2", "in"), |i| {
            i.label("I")
                .color(SemanticColor::Rose)
                .position(AnnotationPosition::After)
        });
    assert!(builder.to_dsl().ends_with(
        "voltage \"V_1\" across R1.in -> R1.out [side=top style=signs]\ncurrent \"I\" along R1.out -> R2.in #rose [pos=after]\n"
    ));
    let mut compiler = Compiler::default();
    assert_eq!(
        builder
            .compile_into(&mut compiler)
            .unwrap()
            .annotations()
            .len(),
        2
    );
}

#[test]
fn subcircuits_carry_their_references() {
    let source = "subcircuit cell [name] {
  resistor:A at (0,0) #amber
  resistor:B at (200,0) #amber
  A.out -> B.in #blue [ortho]
  voltage \"V_{{name}}\" across A.in -> B.out
  expose in = A.in
  expose out = B.out
}
cell:X at (100,100) [name=x]
cell:Y at (100,300) [name=y]
X.out -> Y.in #blue [ortho]
current \"I\" along X.out -> Y.in";
    let mut compiler = Compiler::default();
    let doc = compiler.compile(source).unwrap();
    let refs: Vec<_> = doc
        .annotations()
        .iter()
        .map(|a| (doc.endpoint(a.from), doc.endpoint(a.to), a.label, a.line))
        .collect();
    let expected = [
        ("X_A.in", "X_B.out", "V_x", 5),
        ("Y_A.in", "Y_B.out", "V_y", 5),
        ("X_B.out", "Y_A.in", "I", 12),
    ];
    assert_eq!(
        refs,
        expected.map(|(a, b, l, n)| (a.into(), b.into(), l, n))
    );
}

#[test]
fn edits_remove_the_references_that_lose_their_target() {
    let source = with(
        "voltage across R1.in -> R1.out\ncurrent along R2.a -> R1.b [pos=before]\ncurrent along V1.out -> R1.in",
    )
    .replace("R2.a", "R2.in")
    .replace("R1.b", "R1.r");
    let cut = patch_source(
        &source,
        &[Edit::RemoveConnection {
            from: "R1.out",
            to: "R2.in",
        }],
    )
    .unwrap();
    assert!(!cut.contains("R2.in -> R1.r") && cut.contains("voltage across R1.in"));
    assert!(cut.contains("current along V1.out") && compile(&cut).is_ok());

    let gone = patch_source(
        &source,
        &[Edit::RemoveComponent {
            id: "R1",
            remove_connections: true,
        }],
    )
    .unwrap();
    assert!(!gone.contains("voltage") && !gone.contains("current"));
    assert!(compile(&gone).is_ok());

    // A broken source cannot resolve aliases, so the written endpoints decide.
    let broken = format!("{source}\nnot a declaration").replace("R1.r [", "R1.out [");
    let cut = patch_source(
        &broken,
        &[Edit::RemoveConnection {
            from: "R1.out",
            to: "R2.in",
        }],
    )
    .unwrap();
    assert!(!cut.contains("R2.in -> R1.out"));
}

#[test]
fn overlaps_name_the_covered_element() {
    let clear = with("voltage across R1.in -> R1.out");
    assert!(
        compile(&clear)
            .unwrap()
            .check_annotation_overlaps()
            .is_empty()
    );
    let crowded = "resistor:R1 at (100,100) #amber\nresistor:R2 at (100,160) #amber\nvoltage across R1.in -> R1.out [side=bottom]";
    let doc = compile(crowded).unwrap();
    let hits = doc.check_annotation_overlaps();
    assert!(hits.iter().any(|h| h.target_index == 1), "{hits:?}");
}

/// The baseline of a label from the stroke. An arrowhead is 4 units high on each side.
#[test]
fn scripts_clear_the_arrow() {
    use AnnotationSide::{Bottom, Top};
    for (label, side, baseline) in [
        // Scripts that point away from the stroke, and labels without scripts, stay where they were.
        ("I", Top, -7.),
        ("I", Bottom, 15.),
        ("I^2", Top, -7.),
        ("I_1", Bottom, 15.),
        // The others move out, further when a script has a script of its own.
        ("I_1", Top, -11.9),
        ("I_{a_b}", Top, -15.33),
        ("I^2", Bottom, 18.85),
        ("x^{a^b}", Bottom, 21.545),
        ("I_1^2", Top, -11.9),
        ("I_1^2", Bottom, 18.85),
        // An escaped character is text, and so is a brace that is never closed.
        (r"I\_1", Top, -7.),
        (r"I\^2", Bottom, 15.),
        (r"I_\rm{1", Top, -7.),
    ] {
        for mark in ["current \"L\" along", "voltage \"L\" across"] {
            let source = format!(
                "resistor:R1 at (100,200) #amber\nresistor:R2 at (400,200) #amber\nR1.out -> R2.in #slate [line]\n{} R1.out -> R2.in [side={side}]",
                mark.replace('L', label)
            );
            let doc = compile(&source).unwrap();
            let m = &doc.annotations()[0].mark;
            assert_eq!(milli(m.label.y - m.start.y), baseline, "{source}");
        }
        // Beside a vertical stroke the text does not reach the arrow.
        for (beside, x) in [("right", 8.), ("left", -8.)] {
            let turned = format!(
                "resistor:R1 at (200,100) #amber [orientation=down]\nresistor:R2 at (200,400) #amber [orientation=down]\nR1.out -> R2.in #slate [line]\ncurrent \"{label}\" along R1.out -> R2.in [side={beside}]"
            );
            let doc = compile(&turned).unwrap();
            let m = &doc.annotations()[0].mark;
            assert_eq!(milli(m.label.x - m.start.x), x);
            assert_eq!(milli(m.label.y - (m.start.y + m.end.y) / 2.), 4.);
        }
    }
}

/// The expected positions in the next three tests are those of `@schemd/core`.
#[test]
fn scripts_add_to_the_slope_of_the_arrow() {
    for (label, side, y) in [
        ("I", "top", 228.898),
        ("I_1", "top", 223.),
        ("I^2", "top", 227.9),
        ("I", "bottom", 279.102),
        ("I_1", "bottom", 280.1),
        ("I^2", "bottom", 283.95),
    ] {
        let source = format!(
            "resistor:R1 at (100,200) #amber\nresistor:R2 at (400,300) #amber\nR1.out -> R2.in #slate [line]\ncurrent \"{label}\" along R1.out -> R2.in [side={side}]"
        );
        let doc = compile(&source).unwrap();
        assert_eq!(milli(doc.annotations()[0].mark.label.y), y, "{source}");
    }
}

#[test]
fn scripts_move_a_label_only_outside_the_signs() {
    for (label, side, y) in [
        // Between the signs nothing lies under the text.
        ("V_1", "top", 154.),
        ("V^2", "bottom", 232.),
        // A label too wide for the gap sits outside it.
        ("VVVVVVVV", "top", 141.),
        ("VVVVVVV_1", "top", 136.1),
        ("VVVVVVV^1", "top", 141.),
        ("VVVVVVVV", "bottom", 245.),
        ("VVVVVVV_1", "bottom", 245.),
        ("VVVVVVV^1", "bottom", 248.85),
    ] {
        let source = format!(
            "resistor:R1 at (200,200) #amber\nvoltage \"{label}\" across R1.in -> R1.out [style=signs side={side}]"
        );
        let doc = compile(&source).unwrap();
        assert_eq!(milli(doc.annotations()[0].mark.label.y), y, "{source}");
    }
}

#[test]
fn references_with_scripts_share_a_side() {
    let source = "resistor:R1 at (100,200) #amber
resistor:R2 at (400,200) #amber
R1.out -> R2.in #slate [line]
current \"I_1\" along R1.out -> R2.in [side=top pos=before]
current \"I_2\" along R1.out -> R2.in [side=top]
current \"I^3\" along R1.out -> R2.in [side=bottom]
voltage \"V_1\" across R1.out -> R2.in [side=top]
current along R1.out -> R2.in [side=top pos=after]";
    let doc = compile(source).unwrap();
    let marks: Vec<_> = doc
        .annotations()
        .iter()
        .map(|a| (milli(a.mark.start.y), milli(a.mark.label.y)))
        .collect();
    assert_eq!(
        marks[..4],
        [(188., 176.1), (188., 176.1), (212., 230.85), (152., 140.1)]
    );
    // Without a label only the arrow takes space.
    assert_eq!(marks[4].0, 188.);
    assert!(doc.check_annotation_overlaps().is_empty());
}

#[test]
fn a_script_can_push_a_label_off_a_fixed_sheet() {
    for (label, height) in [("I", 131), ("I^2", 135)] {
        let source = format!(
            "junction:J1 at (100,100) #slate\njunction:J2 at (400,100) #slate\nJ1.node -> J2.node #slate [line]\ncurrent \"{label}\" along J1.node -> J2.node [side=bottom]"
        );
        let sheet = |height| Options {
            bounds: Some((500, height)),
            ..Options::default()
        };
        assert!(compile_with(&source, sheet(height)).is_ok(), "{label}");
        let e = compile_with(&source, sheet(height - 1)).unwrap_err();
        assert_eq!((e.code, e.line), (Code::Geometry, 4), "{label}");
    }
}

/// Labels that are not well formed, read as `@schemd/core` reads them.
#[test]
fn malformed_scripts_are_read_as_in_core() {
    let runs = |s: &str| {
        parse_math_label(s)
            .into_iter()
            .map(|p| (p.value, milli(p.shift)))
            .collect::<Vec<_>>()
    };
    let text = |s: &str, shift| (s.to_string(), shift);
    for open in [r"I_\rm{1", r"I^\text{1", r"I_\mathrm{1"] {
        assert_eq!(runs(open), [text("I{1", 0.)], "{open}");
    }
    assert_eq!(runs(r"I_\rm{1}"), [text("I", 0.), text("1", 0.35)]);
    assert_eq!(
        runs("I_{_}x"),
        [text("I", 0.), text("}", 0.595), text("x", 0.35)]
    );
}

#[cfg(feature = "svg")]
#[test]
fn nested_script_offsets_round_as_in_core() {
    let svg = render_math_label("I_{a_{b_{c_d}}}");
    assert!(
        svg.ends_with(r#"<tspan dy="-0.8865em" font-size="100%"></tspan>"#),
        "{svg}"
    );
}

#[test]
fn a_wire_between_a_label_and_its_arrow_is_noticed() {
    use AnnotationSide::{Bottom, Top};
    for (label, side, free, y) in [
        ("I_1", Top, Bottom, 181),
        ("I_{a_b}", Top, Bottom, 178),
        ("I^2", Bottom, Top, 219),
        ("x^{a^b}", Bottom, Top, 222),
    ] {
        let source = format!(
            "resistor:R1 at (100,200) #amber\nresistor:R2 at (600,200) #amber\njunction:J1 at (250,{y}) #slate\njunction:J2 at (450,{y}) #slate\nR1.out -> R2.in #slate [line]\nJ1.node -> J2.node #slate [line]\ncurrent \"{label}\" along R1.out -> R2.in"
        );
        let fixed = format!("{source} [side={side}]");
        let doc = compile(&fixed).unwrap();
        let [hit] = &doc.check_annotation_overlaps()[..] else {
            panic!("one overlap: {fixed}")
        };
        assert_eq!((hit.target_kind, hit.target_index), ("wire", 1));
        // An automatic side takes the free one.
        let doc = compile(&source).unwrap();
        assert_eq!(doc.annotations()[0].mark.side, free);
        assert!(doc.check_annotation_overlaps().is_empty());
    }
}

#[cfg(feature = "svg")]
#[test]
fn drawings_carry_references_through_recovery() {
    let source = with(
        "voltage \"V<1>\" across R1.in -> R1.out brand [side=top]\ncurrent \"I_2\" along R1.out -> R2.in [side=right pos=after]\nvoltage across R2.in -> R2.out [style=signs]",
    );
    let doc = compile(&source).unwrap();
    let full = doc
        .render(RenderOptions {
            mode: Mode::Full,
            ..Default::default()
        })
        .unwrap();
    assert!(full.contains("aria-label=\"current I2 from R1.out to R2.in\""));
    let back = parse_schematic_svg(&full).unwrap();
    assert_eq!(back.annotations[0].label, "V<1>");
    assert_eq!(
        back.annotations[1].quantity,
        Quantity::Current(AnnotationPosition::After)
    );
    let tail: Vec<_> = back.source.lines().rev().take(4).collect();
    assert_eq!(
        tail,
        [
            "voltage across R2.in -> R2.out [style=signs]",
            "current \"I_2\" along R1.out -> R2.in [side=right pos=after]",
            "voltage \"V<1>\" across R1.in -> R1.out #brand [side=top]",
            ""
        ]
    );
    // The default drawing keeps a figure free of hooks.
    let figure = doc.render(RenderOptions::default()).unwrap();
    assert!(figure.contains("schematic-annotation--voltage") && !figure.contains("data-"));
    let bare = doc.to_resvg_svg(Palette::Dark).unwrap();
    assert!(!bare.contains("currentColor") && !bare.contains("marker-end"));
    let signs =
        compile("resistor:R1 at (100,100) #amber\nvoltage across R1.in -> R1.out [style=signs]")
            .unwrap();
    assert!(
        !signs
            .render(RenderOptions::default())
            .unwrap()
            .contains("<marker")
    );
}

#[test]
fn damaged_references_never_panic() {
    let seed = with(
        "voltage \"V_1\" across R1.in -> R1.out [side=top style=signs]\ncurrent \"I\" along R1.out -> R2.in [pos=before]",
    );
    let start = LOOP.len() + 1;
    let mut state = 90210u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as usize
    };
    let mut accepted = 0;
    for _ in 0..20_000 {
        let mut s = seed.clone();
        let a = start + next() % (s.len() - start);
        let b = (a + next() % 7).min(s.len());
        let piece = [
            "",
            "\"",
            "->",
            " ",
            "[",
            "]",
            "💡",
            ".",
            "R2",
            "side=left",
            "\n",
        ][next() % 11];
        s.replace_range(a..b, piece);
        match compile(&s) {
            Ok(doc) => {
                accepted += 1;
                for a in doc.annotations() {
                    let Mark {
                        start, end, label, ..
                    } = a.mark;
                    assert!(
                        [start, end, label]
                            .iter()
                            .all(|p| p.x.is_finite() && p.y.is_finite())
                    )
                }
                assert!(compile(&doc.format()).is_ok(), "{s}")
            }
            Err(_) => assert!(!diagnose(&s, Options::default()).is_empty(), "{s}"),
        }
    }
    assert!(accepted > 500, "{accepted}");
}

#[test]
fn remove_connection_drops_current_on_same_subcircuit_instance_wire() {
    let source = r#"subcircuit pair {
  resistor:R1 "1k" at (0,0) #amber
  resistor:R2 "2k" at (200,0) #blue
  expose a = R1.out
  expose b = R2.in
}
pair:U1 at (120,160)
U1.a -> U1.b #blue [line]
current "I" along U1.a -> U1.b"#;
    let patched = patch_source(
        source,
        &[Edit::RemoveConnection {
            from: "U1.a",
            to: "U1.b",
        }],
    )
    .unwrap();
    assert!(!patched.contains("current \"I\""));
    let mut compiler = Compiler::default();
    assert!(compiler.compile(&patched).is_ok());
}

#[test]
fn diagnose_keeps_self_annotation_alongside_syntax_error() {
    let source = "resistor:R1 \"a\" at (200,200) #amber\nvoltage \"V1\" across R1.in -> R1.in\nvoltage \"V2\" along R1.in -> R1.out";
    let diags = diagnose(source, Options::default());
    let pairs: Vec<_> = diags.iter().map(|d| (d.line, d.subcode)).collect();
    assert!(pairs.contains(&(2, Subcode::SelfAnnotation)), "{pairs:?}");
    assert!(pairs.contains(&(3, Subcode::InvalidSource)), "{pairs:?}");
}
