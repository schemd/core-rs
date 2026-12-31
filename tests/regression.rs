use schemd_core::*;

const BASIC: &str = "resistor:R at (160,160) #amber\nport:O right-of R by 70 #cyan\nR.r -> O.in #blue [ortho net=OUT]";

#[test]
fn aliases_and_buses() {
    let source = "bus:B at (350,200) #cyan [type=joiner inputs=4 width=16]\nport:P at (650,200) #blue [width=16]\nB.out -> P.in #blue [width=16]";
    let d = compile(source).unwrap();
    assert_eq!(d.wires()[0].from.port, "bus");
    assert_eq!(d.nets()[0].width, 16);
    assert_eq!(
        compile(&source.replace(" [width=16]", ""))
            .unwrap_err()
            .code,
        Code::Topology
    );
    let controlled = "controlled:U at (300,300) #blue [controls=32 targets=32]";
    let doc = compile(controlled).unwrap();
    assert_eq!(doc.components()[0].ports().len(), 192);
    assert!(doc.components()[0].port("out64").is_some());
}

#[test]
fn bounds_include_the_terminals_and_labels() {
    let s = "port:O5 at (800,150) #emerald";
    for width in [760, 820, 845] {
        let o = Options {
            bounds: Some((width, 440)),
            ..Options::default()
        };
        assert_eq!(compile_with(s, o).unwrap_err().code, Code::Geometry);
    }
    let opts = parse_fence(r#"schemd bounds="846x440" title="A & B" labels="none""#).unwrap();
    assert_eq!(compile_with(s, opts).unwrap().sheet().width, 846.);
    assert_eq!(compile(s).unwrap().sheet().x, 730.);
    assert!(parse_fence("schemd bounds=\"1x64\"").is_err());
}
#[test]
fn placement_uses_a_graph_not_source_order() {
    let doc=compile("resistor:B right-of A by 100 aligned-y with A.out at in #blue\nresistor:A at (50,150) #amber [orientation=down]").unwrap();
    let parts = doc.components();
    assert_eq!(
        parts[1].port("out").unwrap().point,
        parts[0]
            .port("in")
            .map(|p| Point {
                x: 50.,
                y: p.point.y
            })
            .unwrap()
    );
    assert_eq!(
        compile("port:A right-of B #blue\nport:B above A #blue")
            .unwrap_err()
            .code,
        Code::Placement
    );
    let s = (0..2000)
        .map(|i| format!("port:P{i} right-of P{} #blue\n", i + 1))
        .collect::<String>()
        + "port:P2000 at (100,100) #blue";
    assert_eq!(compile(&s).unwrap_err().code, Code::Placement);
}
#[test]
fn aliases_merge_named_nets_transitively() {
    let source = "source:V #blue\nground:G #slate\nport:P #blue\nport:A #blue\nport:B #blue\nV.out -> P.in #blue [net=X]\nA.out -> G.in #blue [net=X]";
    let d = compile(source).unwrap();
    assert_eq!(d.nets().len(), 1);
    assert_eq!(d.nets()[0].terminals.len(), 4);
    let findings = d.audit();
    assert!(findings.contains(&Finding::ShortedSupply { net: 0 }));
    assert!(findings.contains(&Finding::UnconnectedComponent { component: 4 }));
}
#[test]
fn shared_trunk_joins_the_nearest_existing_segment() {
    let src = "port:A at (100,100) #blue\nport:B at (600,100) #amber\nresistor:R at (350,350) #cyan [orientation=down]\nA.out -> B.in #blue [ortho]\nA.out -> R.in #cyan [ortho trunk]";
    let d = compile(src).unwrap();
    assert_eq!(d.wires()[1].points[0], Point { x: 350., y: 100. });
    assert_eq!(d.nets().len(), 1);
    assert_eq!(
        compile(&src.replace("ortho trunk", "trunk"))
            .unwrap_err()
            .code,
        Code::Topology
    );
}
#[test]
fn parameterized_blocks_preserve_the_definition_line() {
    let mut compiler = Compiler::default();
    let source = r#"subcircuit cell [value] {
 resistor:R "{{value}}" at (0,0) #blue
 expose a = R.in
}
subcircuit pair [r="10 k"] {
 cell:I at (50,0) [value="{{r}}"]
 expose a = I.a
}
port:P at (120,100) #blue
P.out -> U.a #cyan
pair:U at (400,100)"#;
    let doc = compiler.compile(source).unwrap();
    let r = &doc.components()[1];
    assert_eq!(
        (r.id, r.label, r.line, r.center.x),
        ("U_I_R", "10 k", 2, 450.)
    );
    assert_eq!(doc.wires()[0].to.port, "in");
    assert!(
        compiler
            .compile("subcircuit a {\na:Y at (0,0)\n}\na:X at (0,0)")
            .is_err()
    );
    assert!(compiler.compile(BASIC).is_ok());
}
#[test]
fn fit_wires_respects_logical_pin_order() {
    let src = "port:A at (110,300) #blue\nport:B at (110,100) #blue\ncnot:U at (350,100) #cyan [fit=wires]\nA.out -> U.in1 #blue\nB.out -> U.in2 #blue";
    let d = compile(src).unwrap();
    let u = &d.components()[2];
    assert_eq!(u.center.y, 200.);
    assert_eq!(u.port("control").unwrap().point.y, 300.);
    assert_eq!(u.port("target").unwrap().point.y, 100.);
}
#[test]
fn bounded_inputs() {
    let limits = Limits::default();
    for reduced in [
        Limits { work: 0, ..limits },
        Limits {
            source_characters: 5,
            ..limits
        },
        Limits {
            connections: 0,
            ..limits
        },
        Limits {
            terminals: 1,
            ..limits
        },
        Limits {
            components: 1,
            ..limits
        },
    ] {
        assert_eq!(
            compile_with(
                BASIC,
                Options {
                    limits: reduced,
                    ..Options::default()
                }
            )
            .unwrap_err()
            .code,
            Code::Limit
        )
    }
    for bad in [
        "#abc;stroke:red",
        "url(https://example.org)",
        "rgb(1,2,300)",
        "hsl(20 20% 20% / 2)",
        "#aa",
        "red\\\"",
    ] {
        assert!(
            compile(&format!("port:P at (100,100) {bad}")).is_err(),
            "{bad}"
        );
    }
}

#[cfg(feature = "svg")]
#[test]
fn escaped_utf8_and_exact_output_budget() {
    let src = r#"resistor:R "μ & </text><script> \alpha_{θ}" at (100,100) #blue [orientation=up]"#;
    let s = compile(src).unwrap().to_svg().unwrap();
    assert!(s.contains("&lt;script&gt;") && s.contains('α') && s.contains("rotate(270)"));
    assert!(!s.contains("<script>"));
    let mut buf = String::new();
    let mut opts = Options::default();
    opts.limits.svg_output_bytes = s.len();
    compile_with(src, opts)
        .unwrap()
        .render_into(&mut buf)
        .unwrap();
    assert_eq!(s, buf);
    opts.limits.svg_output_bytes -= 1;
    assert_eq!(
        compile_with(src, opts)
            .unwrap()
            .render_into(&mut buf)
            .unwrap_err()
            .code,
        Code::Limit
    );
    assert!(buf.is_empty());
}
#[test]
fn deterministic_mutations() {
    let seeds = [
        BASIC,
        "ic:I at (0,0) #blue [left=\"a,b\" right=\"c\"]",
        "subcircuit foo {\nport:P at (0,0) #blue\n}\nfoo:A at (0,0)",
        "and:G \"\\phi^{a}\" at (0,0) #cyan [inputs=2]",
    ];
    let mut state = 2731u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as usize
    };
    let mut compiler = Compiler::default();
    for _ in 0..20000 {
        let seed = seeds[next() % seeds.len()];
        let start = next() % seed.len();
        let end = (start + next() % 6).min(seed.len());
        let mut s = seed.to_owned();
        s.replace_range(
            start..end,
            [
                "", "\"", "->", "\0", "💡", "[", "{{x}}", ":", "1", "\\", "é",
            ][next() % 11],
        );
        if let Ok(doc) = compiler.compile(&s) {
            assert!(doc.sheet().width.is_finite());
            for w in doc.wires() {
                assert!(w.points.iter().all(|p| p.x.is_finite() && p.y.is_finite()))
            }
            #[cfg(feature = "svg")]
            assert_eq!(doc.to_svg().unwrap(), doc.to_svg().unwrap())
        }
    }
}

#[test]
fn crossings_do_not_connect_nets() {
    let source = "port:A at (80,300) #blue\nport:B at (720,300) #blue\nport:C at (400,80) #cyan [orientation=down]\nport:D at (400,520) #cyan [orientation=down]\nA.out -> B.in #blue [ortho]\nC.out -> D.in #cyan [ortho]";
    let doc = compile(source).unwrap();
    assert_eq!(doc.nets().len(), 2);
    assert_eq!(doc.wires()[1].bridges, [(0, Point { x: 400., y: 300. })]);
    assert_eq!(
        compile(&source.replace("ortho", "line")).unwrap_err().code,
        Code::Routing
    );
    let mut o = Options::default();
    o.limits.wire_crossings = 0;
    assert_eq!(compile_with(source, o).unwrap_err().code, Code::Limit);
    #[cfg(feature = "svg")]
    assert!(doc.to_svg().unwrap().contains("a5 5"));
}

#[cfg(feature = "svg")]
#[test]
fn uml_boxes_grow_with_their_text() {
    let source = r#"class:C "A class with a rather long name" at (300,200) #blue [attributes="+ id: Uuid; + total: Money" operations="+ pay()" stereotype="entity"]"#;
    let svg = compile(source)
        .unwrap()
        .render(RenderOptions::default())
        .unwrap();
    assert_eq!(svg.matches("schematic-uml-row").count(), 3);
    assert!(svg.contains("«entity»") && svg.contains("+ total: Money"));
    assert!(
        svg.contains(r#"width="213.826" height="114" rx="2""#),
        "{svg}"
    );
}

#[test]
fn absolute_coordinates_round_decimal_ties_before_float_conversion() {
    for (input, expected) in [
        ("128.0005", 128.001),
        ("-128.0005", -128.001),
        ("128.00049999999999999", 128.),
        ("-0.0005", -0.001),
        ("-0.0004", 0.),
        ("0.9995", 1.),
    ] {
        let src = format!("resistor:A at ({input},{input}) #blue");
        let p = compile(&src).unwrap().components()[0].center;
        assert_eq!((p.x, p.y), (expected, expected), "{input}");
        assert_eq!(p.x.is_sign_negative(), expected < 0.);
    }
    let overlapping = "resistor:A at (128.0005,150) #amber [labels=none]\nresistor:B at (212,150) #blue [labels=none]";
    assert_eq!(compile(overlapping).unwrap_err().subcode, Subcode::Overlap);
    assert!(compile("resistor:A at (128.0005x,150) #blue").is_err());
}

#[cfg(feature = "svg")]
#[test]
fn reused_standalone_art_takes_each_components_color() {
    let svg = compile("junction:A at (100,100) #123456\nresistor:B at (250,100) #amber\njunction:C at (400,100) #abcdef")
        .unwrap().to_svg().unwrap();
    assert_eq!(svg.matches(r#"<circle fill="#).count(), 2);
    for color in ["#123456", "#abcdef"] {
        assert!(svg.contains(&format!(r#"<circle fill="{color}""#)), "{svg}");
    }
}

#[cfg(feature = "svg")]
#[test]
fn fractional_bridge_endpoints_stay_on_the_millipoint_grid() {
    let parts = "junction:H1 at (100,124.004) #blue
junction:H2 at (400,124.004) #blue
junction:V1 at (220,60) #blue
junction:V2 at (220,450) #blue
H1.node -> H2.node #blue [ortho]";
    for (from, to, path) in [
        (
            "V1",
            "V2",
            "M 220 60 V 119.004 A 5 5 0 0 0 220 129.004 V 450",
        ),
        (
            "V2",
            "V1",
            "M 220 450 V 129.004 A 5 5 0 0 1 220 119.004 V 60",
        ),
    ] {
        let src = format!("{parts}\n{from}.node -> {to}.node #cyan [ortho]");
        let doc = compile(&src).unwrap();
        assert_eq!(doc.wires()[1].path_data(true), path);
        if from == "V2" {
            assert!(doc.to_svg().unwrap().contains("V129.004a5 5"));
        }
        for mode in [Mode::Static, Mode::EmbeddedCss, Mode::Full] {
            let svg = doc
                .render(RenderOptions {
                    mode,
                    ..Default::default()
                })
                .unwrap();
            assert!(svg.contains(path), "{mode:?}");
        }
    }
}

#[test]
fn touching_resistors_remain_valid() {
    let doc = compile(
        "resistor:A at (100.00049999999999,150) #amber [labels=none]\nresistor:B at (184,150) #blue [labels=none]",
    )
    .unwrap();
    assert_eq!(doc.components()[0].center.x, 100.);
}

#[test]
fn note_preserves_unrounded_document_width() {
    let doc = compile(r#"note:T "Database completed" at (250,200) #blue"#).unwrap();
    let json = doc.document_json();
    assert!(
        json.contains(r#""bodyWidth":138.51999999999998,"#),
        "{json}"
    );
    #[cfg(feature = "svg")]
    {
        let svg = doc.render(RenderOptions::default()).unwrap();
        assert!(svg.contains(r#"id="schematic-pk8awx-title""#), "{svg}");
    }
}

#[test]
fn expanding_a_block_preserves_the_gap() {
    let mut c = Compiler::default();
    let src = "subcircuit cell {\nresistor:R at (0,0) #amber\nresistor:S right-of R by 120.0004999 #blue\n}\ncell:U at (120,100)";
    let doc = c.compile(src).unwrap();
    assert_eq!(doc.components()[1].center.x, 332.);
}

#[test]
fn large_finite_numbers_do_not_saturate() {
    assert_eq!(format_number(1e16), "10000000000000000");
    assert_eq!(format_number(-1e16), "-10000000000000000");
}

#[cfg(feature = "svg")]
#[test]
fn nested_math_does_not_saturate_the_span_offset() {
    let src = format!(
        "resistor:A \"R{}x{}\" at (150,150) #blue",
        "_{".repeat(100),
        "}".repeat(100)
    );
    let doc = compile(&src).unwrap();
    let svg = doc
        .render(RenderOptions {
            mode: Mode::Full,
            ..Default::default()
        })
        .unwrap();
    assert!(svg.contains(r#"dy="3606972142771944em""#));
}

#[test]
fn independent_row_with_one_distant_pair_fits_default_work_limit() {
    use std::fmt::Write;
    let mut source = String::new();
    for i in 0..=2250 {
        let (x, y) = if i == 2250 {
            (100, 600_000)
        } else {
            (100 + 240 * i, 100)
        };
        writeln!(source, "resistor:A{i} at ({x},{y}) #amber [labels=none]").unwrap();
        writeln!(
            source,
            "resistor:B{i} at ({},{y}) #blue [labels=none]",
            x + 120
        )
        .unwrap();
        writeln!(source, "A{i}.out -> B{i}.in #cyan [ortho]").unwrap();
    }
    let doc = compile(&source).unwrap();
    assert_eq!(doc.wires().len(), 2251);
}

#[cfg(feature = "svg")]
#[test]
fn detailed_quantum_gate_preserves_symbol_id_and_reference() {
    let doc = compile(r#"qgate:T "Encode" at (250,200) #blue [parameter="θ"]"#).unwrap();
    for mode in [Mode::Static, Mode::EmbeddedCss, Mode::Full] {
        let svg = doc
            .render(RenderOptions {
                mode,
                id_prefix: "test",
                ..Default::default()
            })
            .unwrap();
        let key = "test-symbol-quantum-shell-67.74000000000001-65";
        assert!(svg.contains(&format!("id=\"{key}\"")), "{mode:?}");
        assert!(svg.contains(&format!("href=\"#{key}\"")), "{mode:?}");
    }
    let standalone = doc.to_svg().unwrap();
    assert!(standalone.contains(r#"width="67.74000000000001""#));
    let note = compile(r#"note:T "Database completed" at (250,200) #blue"#)
        .unwrap()
        .to_svg()
        .unwrap();
    assert!(note.contains(r#"width="138.51999999999998""#));
}

#[test]
fn draft_blocks_keep_the_comparison_budget() {
    use std::fmt::Write;
    let mut source = String::from("resistor:R0 #amber\n");
    for i in 1..65 {
        writeln!(
            source,
            "resistor:R{i} #amber\nR{}.out -> R{i}.in #blue [ortho]",
            i - 1
        )
        .unwrap();
    }
    let mut options = Options::default();
    options.limits.work = 65 * 64 / 2;
    let doc = compile_with(&source, options).unwrap();
    assert_eq!(doc.snapshot(), compile(&source).unwrap().snapshot());
    options.limits.work -= 1;
    let error = compile_with(&source, options).unwrap_err();
    assert_eq!((error.code, error.line), (Code::Limit, 128));
    assert_eq!(error.message, "draft comparison limit");
}

#[test]
fn clearance_search_includes_both_neighboring_rows() {
    for (a, b) in [(100, 99), (100, 100), (99, 100)] {
        let src = format!(
            "resistor:A at (107,{a}) #blue
resistor:B at (200,{b}) #blue
resistor:C at (100,300) #blue
resistor:D at (400,300) #blue
A.out -> C.out #blue [ortho]
B.in -> D.in #blue [ortho]"
        );
        let error = compile(&src).unwrap_err();
        assert_eq!((error.subcode, error.line), (Subcode::WireTooClose, 6));
    }
}

#[test]
fn overlapping_labels_choose_the_first_body_in_source_order() {
    use std::fmt::Write;
    for (x, y) in [(450, 150), (150, 450)] {
        let mut src = format!(
            "resistor:A at ({x},200) #blue
resistor:B at ({y},200) #blue
resistor:C \"A very very long value overlapping several components\" at (300,170) #blue\n"
        );
        for i in 0..25 {
            writeln!(src, "resistor:Z{i} at (100,{}) #blue", 500 + i * 160).unwrap();
        }
        let hits = compile(&src).unwrap().check_label_overlaps();
        let hit = hits
            .iter()
            .find(|h| h.component == 2 && h.label_role == "value")
            .unwrap();
        assert_eq!((hit.target_kind, hit.target_index), ("body", 0));
        assert_eq!(hit.suggested_label_pos, Some("top"));
    }
}

#[test]
fn canonical_colors_keep_alpha_and_case_rules() {
    for (src, kind, canonical) in [
        ("#Amber", "token", "amber"),
        ("#AbC", "css", "#abc"),
        ("rgba(1, 2, 3, 0.5)", "css", "rgb(1 2 3 / 0.5)"),
        ("hsl(180 40% 50% / 25%)", "css", "hsl(180 40% 50% / 25%)"),
    ] {
        assert_eq!(parse_color(src).unwrap(), (kind, canonical.to_owned()));
    }
}

#[test]
fn reports_underline_lines_longer_than_a_format_width() {
    let label = "x".repeat(70_000);
    let source =
        format!("resistor:A at (100,100) #blue\nresistor:B \"{label}\" at (100,100) #blue");
    let error = compile(&source).unwrap_err();
    assert_eq!(error.line, 2);
    let width = source.lines().nth(1).unwrap().len();
    let report = error.render_report(&source);
    assert!(report.contains(&format!("  | {}\n", "^".repeat(width))));
    // A caret far into the line needs as much padding.
    let mut error = error;
    (error.column, error.end_column) = (Some(70_001), Some(70_003));
    let report = error.render_report(&source);
    assert!(report.contains(&format!("  | {}^^\n", " ".repeat(70_000))));
}

#[test]
fn crossing_straight_wires_report_the_first_pair_in_source_order() {
    // The first and the last wire coincide, and the one between crosses both. `@schemd/core` reports line 5.
    let source = "nor:C0 at (100,100) #amber [standard=iec orientation=down]
xor:C1 at (300,124) #blue [inputs=3]
xor:C2 at (500,100) #amber [outputs=7]
C1.in3 -> C2.out3 #cyan
C0.in1 -> C2.in2 #cyan
C1.in3 -> C2.out3 #blue";
    let error = compile(source).unwrap_err();
    assert_eq!(
        (error.subcode, error.line),
        (Subcode::WireRouteIntersects, 5)
    );
}

#[test]
fn curves_of_other_nets_count_toward_the_routing_limit() {
    use std::fmt::Write;
    let run = |curves: usize, work: usize| {
        let mut source = String::from(
            "junction:P at (-400,100) #blue\njunction:Q at (1300,3900) #blue\nP.node -> Q.node #blue [ortho]\n",
        );
        for i in 0..curves {
            let y = i * 10;
            writeln!(source, "junction:A{i} at ({},{y}) #blue", i % 2 * 40).unwrap();
            writeln!(source, "junction:B{i} at ({},{y}) #blue", 900 + i % 2 * 40).unwrap();
            writeln!(source, "A{i}.node -> B{i}.node #blue [bezier]").unwrap();
        }
        let mut options = Options::default();
        options.limits.work = work;
        compile_with(&source, options).map(|d| d.wires().len())
    };
    assert_eq!(run(200, Limits::default().work).unwrap(), 201);
    assert_eq!(run(0, 100_000).unwrap(), 1);
    let error = run(400, 100_000).unwrap_err();
    assert_eq!(
        (error.code, error.message.as_ref()),
        (Code::Limit, "routing work limit")
    );
}
