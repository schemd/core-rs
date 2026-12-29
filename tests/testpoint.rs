//! Wires that meet at a test point or a junction, as in `@schemd/core`.
use schemd_core::*;

const SHEET: &str = "schemd bounds=\"800x600\" title=\"t\"";
const PARTS: [&str; 5] = [
    "resistor:RA at (160,220) #amber",
    "resistor:RB at (520,220) #amber",
    "resistor:RC at (340,80) #amber [orientation=down]",
    "resistor:RD at (340,380) #amber [orientation=down]",
    "resistor:RE at (520,350) #amber",
];
const PINS: [&str; 5] = ["RA.out", "RB.in", "RC.out", "RD.in", "RE.in"];

fn draw(source: &str) -> Result<Vec<Vec<(f64, f64)>>, Error> {
    let doc = compile_with(source, parse_fence(SHEET)?)?;
    Ok(doc
        .wires()
        .iter()
        .map(|w| w.points.iter().map(|p| (p.x, p.y)).collect())
        .collect())
}
/// A wire from each of the first parts to X at (340, 220), with these markers there.
fn star(point: &str, markers: &[&str]) -> String {
    let mut s = format!("{point}\n{}\n", PARTS[..markers.len()].join("\n"));
    for (pin, marker) in PINS.iter().zip(markers) {
        s += &format!("{pin} -> X.node #amber [ortho marker-end={marker}]\n")
    }
    s
}
/// Whether the last run enters the centre with room for a marker 12 units long.
fn enters_back(wire: &[(f64, f64)], center: (f64, f64)) -> bool {
    let [.., p, q] = wire else { return false };
    *q == center && (p.0 - q.0).abs() + (p.1 - q.1).abs() > 12.
}
/// The side by which the wire reaches its last point.
fn side(wire: &[(f64, f64)]) -> (bool, bool, bool) {
    let [.., p, q] = wire else { panic!() };
    (p.0 < q.0, p.0 > q.0, p.1 < q.1)
}

#[test]
fn wires_meet_at_the_centre_from_every_side() {
    let straight = [
        [(202., 220.), (340., 220.)],
        [(478., 220.), (340., 220.)],
        [(340., 122.), (340., 220.)],
        [(340., 338.), (340., 220.)],
    ];
    for point in [
        "testpoint:X at (340,220) #slate",
        "testpoint:X \"5 V\" at (340,220) #slate",
        "testpoint:X at (340,220) #slate [labels=none]",
        "junction:X \"5 V\" at (340,220) #slate",
    ] {
        for set in 1..16 {
            let mut s = format!("{point}\n{}\n", PARTS[..4].join("\n"));
            let sides: Vec<_> = (0..4).filter(|i| set >> i & 1 == 1).collect();
            for &i in &sides {
                s += &format!("{} -> X.node #amber [ortho]\n", PINS[i])
            }
            let expected: Vec<_> = sides.iter().map(|&i| straight[i].to_vec()).collect();
            assert_eq!(draw(&s).unwrap(), expected, "{point} {sides:?}");
        }
    }
}

#[test]
fn a_fifth_wire_joins_its_net_beside_the_point() {
    for kind in ["testpoint", "junction"] {
        let point = format!("{kind}:X at (340,220) #slate");
        let wires = draw(&star(&point, &["none"; 5])).unwrap();
        assert_eq!(wires[4], [(478., 350.), (444., 350.), (444., 220.)]);
        // With an arrowhead it cannot join there, and each of the four sides has one already.
        assert!(draw(&star(&point, &["arrow"; 4])).is_ok());
        assert_eq!(
            draw(&star(&point, &["arrow"; 5])).unwrap_err().code,
            Code::Routing
        );
        // Every order is tried once, and the reason is the missing route.
        let mixed = ["arrow", "diamond", "arrow", "triangle", "arrow"];
        assert_eq!(draw(&star(&point, &mixed)).unwrap_err().code, Code::Routing);
    }
}

#[test]
fn an_arrowhead_and_a_diamond_each_have_a_side() {
    for place in [
        "",
        " [label-pos=top]",
        " [label-pos=left]",
        " [label-pos=right]",
    ] {
        let point = format!("testpoint:X at (340,220) #slate{place}");
        for count in [4, 5] {
            for long in 0..count {
                for short in (0..count).filter(|&i| i != long) {
                    let mut markers = ["none"; 5];
                    (markers[long], markers[short]) = ("diamond", "arrow");
                    let wires = draw(&star(&point, &markers[..count]))
                        .unwrap_or_else(|e| panic!("{e}: {place} {long} {short}"));
                    assert!(enters_back(&wires[long], (340., 220.)), "{wires:?}");
                    assert_eq!(wires[short].last(), Some(&(340., 220.)));
                    assert_ne!(side(&wires[long]), side(&wires[short]), "{wires:?}");
                }
            }
        }
    }
}

#[test]
fn another_net_keeps_clear_of_the_circle() {
    let mut s = star(
        "testpoint:X at (340,220) #slate [labels=none]",
        &["none"; 2],
    );
    s += &PARTS[2..4].join("\n");
    s += "\nRC.out -> RD.in #blue [ortho]";
    for p in draw(&s).unwrap()[2].windows(2) {
        let x = (p[0].0.min(p[1].0), p[0].0.max(p[1].0));
        let y = (p[0].1.min(p[1].1), p[0].1.max(p[1].1));
        assert!(x.1 <= 328. || x.0 >= 352. || y.1 <= 208. || y.0 >= 232.);
    }
}

#[test]
fn the_order_of_the_lines_does_not_change_wires_between_the_same_pins() {
    let lines = [
        "A.out -> B.out #blue [ortho]",
        "A.out -> X.node #blue [ortho]",
        "A.out -> X.node #blue [ortho marker-end=open-arrow]",
    ];
    for kind in ["testpoint", "junction"] {
        let parts = format!(
            "{kind}:X at (260,300) #slate [labels=none]\nresistor:A at (240,440) #amber [orientation=down]\nresistor:B at (240,240) #amber [orientation=up]\n"
        );
        let mut drawings = Vec::new();
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let source = parts.clone() + &order.map(|i| lines[i]).join("\n");
            let mut wires: Vec<_> = order.into_iter().zip(draw(&source).unwrap()).collect();
            wires.sort_by_key(|w| w.0);
            drawings.push(wires);
        }
        assert!(drawings.iter().all(|d| *d == drawings[0]), "{drawings:?}");
    }
}

#[test]
fn a_connection_written_again_follows_its_net_without_a_side_left() {
    // Four arrowheads take the four sides, so the last wire lies on the first.
    let point = "testpoint:X at (340,220) #slate";
    let s = star(point, &["arrow"; 4]) + "RA.out -> X.node #rose [ortho marker-end=arrow]";
    let wires = draw(&s).unwrap();
    assert_eq!(wires[4], wires[0]);
}

/// A net of three parts, one of which joins it by a trunk.
const TRUNK: &str = "resistor:T1 at (100,480) #amber\nresistor:T2 at (300,480) #amber\nresistor:T3 at (300,550) #amber\nT1.out -> T2.in #blue [ortho]\nT3.in -> T1.out #blue [ortho trunk]\n";

#[test]
fn a_trunk_in_another_net_does_not_change_a_star() {
    let mut four = ["none"; 5];
    four[4] = "arrow";
    for point in [
        "testpoint:X at (340,220) #slate",
        "junction:X at (340,220) #slate",
    ] {
        for markers in [four, ["none", "arrow", "none", "arrow", "none"]] {
            let alone = draw(&star(point, &markers)).unwrap();
            let both = draw(&(star(point, &markers) + TRUNK)).unwrap();
            assert_eq!(both[..5], alone[..], "{point} {markers:?}");
        }
    }
}

#[test]
fn a_document_with_a_trunk_keeps_its_order_until_a_wire_has_no_route() {
    // Release 0.3.1 has no route for the last wire.
    let parts = "resistor:A at (400,370) #amber\nresistor:B at (120,370) #amber\nresistor:C at (540,230) #amber\nresistor:D at (400,230) #amber\nresistor:E at (260,230) #amber\nresistor:F at (260,370) #amber\n";
    let wires = "A.in -> B.in #blue [ortho]\nC.in -> A.in #blue [ortho trunk]\nD.in -> E.out #cyan [ortho]\nE.out -> F.in #cyan [ortho]";
    assert!(draw(&format!("{parts}{wires}")).is_ok());
    // These routes are the ones of 0.3.1.
    let source = "resistor:A at (120,510) #amber\nresistor:B at (680,370) #amber\nresistor:C at (540,510) #amber\nresistor:D at (400,510) #amber\nresistor:E at (260,370) #amber\nresistor:F at (120,370) #amber\nA.in -> B.out #blue [ortho]\nC.in -> A.in #blue [ortho trunk]\nD.out -> E.in #cyan [ortho]\nE.in -> F.out #cyan [ortho]";
    let wires = draw(source).unwrap();
    let last = [(206., 388.), (192., 388.), (192., 370.), (162., 370.)];
    assert_eq!(wires[3], last);
}

#[test]
fn a_marker_never_takes_a_side_that_has_one() {
    // The wire to RA closes a loop, but the last connection is written once, so it may not lie on another marker.
    let four = ["arrow"; 4];
    for point in [
        "testpoint:X at (340,220) #slate",
        "junction:X at (340,220) #slate",
    ] {
        let source = star(point, &four)
            + PARTS[4]
            + "\nRE.in -> RA.out #rose [ortho]\nRE.in -> X.node #rose [ortho marker-end=arrow]\n";
        // The third net has a trunk itself, so its wires keep the order of the source.
        let own = "\nresistor:G at (600,480) #amber\nG.in -> RA.out #rose [ortho trunk]\n";
        for source in [source.clone(), source.clone() + TRUNK, source + own] {
            let error = draw(&source).unwrap_err();
            assert_eq!(error.subcode, Subcode::WireNoRoute);
        }
    }
}

#[test]
fn a_straight_wire_goes_round_the_text_of_a_test_point() {
    for (place, i) in [("top", 2), ("bottom", 3), ("left", 0), ("right", 1)] {
        let source = format!(
            "testpoint:X at (340,220) #slate [label-pos={place}]\n{}\n{} -> X.node #amber [ortho]",
            PARTS[i], PINS[i]
        );
        assert!(draw(&source).unwrap()[0].len() > 2, "{place}");
        let doc = compile_with(&source, parse_fence(SHEET).unwrap()).unwrap();
        let overlaps = doc.check_label_overlaps();
        assert!(overlaps.iter().all(|o| o.component != 0), "{place}");
    }
}

#[test]
fn a_dashed_and_a_solid_wire_keep_their_places() {
    let parts = "testpoint:X at (260,300) #slate [labels=none]\nresistor:A at (240,440) #amber [orientation=down]\nresistor:B at (240,240) #amber [orientation=up]\nA.out -> B.out #blue [ortho]\n";
    for other in ["dashed", "width=1", "label=\"a\""] {
        let lines = [
            "A.out -> X.node #blue [ortho]".to_owned(),
            format!("A.out -> X.node #blue [ortho {other}]"),
        ];
        let one = draw(&format!("{parts}{}\n{}", lines[0], lines[1])).unwrap();
        let two = draw(&format!("{parts}{}\n{}", lines[1], lines[0])).unwrap();
        assert_ne!(one[1], one[2], "{other}");
        assert_eq!((&one[1], &one[2]), (&two[2], &two[1]), "{other}");
    }
}

#[test]
fn a_wire_that_follows_its_net_may_turn_where_two_wires_cross() {
    let parts = "junction:X at (260,510) #slate [labels=none]\nresistor:A at (540,510) #amber\nresistor:B at (400,510) #amber\nresistor:C at (680,230) #amber\n";
    let star = "A.in -> X.node #amber [ortho marker-end=triangle]\nB.in -> X.node #amber [ortho]\nC.in -> X.node #amber [ortho]\n";
    let wires = draw(&format!(
        "{parts}{star}{}",
        "A.in -> B.in #blue [ortho]\n".repeat(3)
    ))
    .unwrap();
    let last = [
        (498., 510.),
        (454., 510.),
        (454., 540.),
        (346., 540.),
        (346., 510.),
        (358., 510.),
    ];
    assert_eq!(wires[5], last);
}

#[test]
fn the_name_stands_beside_the_circle() {
    let part = |kind| {
        let source = format!("{kind}:X \"5 V\" at (200,200) #slate");
        let doc = compile(&source).unwrap();
        doc.components()[0].text().map(|l| (l.x, l.y, l.anchor))
    };
    assert_eq!(part("testpoint"), part("junction"));
    assert_eq!(
        part("testpoint"),
        [(10., -27., "start"), (10., -10., "start")]
    );
    let fence = || parse_fence("schemd bounds=\"400x120\" title=\"t\"").unwrap();
    let wide = "testpoint:WWWWWWWWWW at (310,60) #slate";
    assert_eq!(
        compile_with(wide, fence()).unwrap_err().code,
        Code::Geometry
    );
    assert!(compile_with(&wide.replace("310", "260"), fence()).is_ok());
}

#[test]
fn a_part_beside_a_test_point_keeps_the_gap_from_its_text() {
    let place = |kind: &str| {
        let source = format!(
            "{kind}:X \"OUTPUT VOLTAGE\" at (160,150) #slate\nresistor:R right-of X by 20 #amber"
        );
        let doc = compile(&source).unwrap();
        let [x, r] = [0, 1].map(|i| doc.components()[i].rectangle());
        (r.l - x.r, doc.components()[1].center.x)
    };
    assert!(
        (place("testpoint").0 - 20.).abs() < 0.01,
        "{:?}",
        place("testpoint")
    );
    // A junction keeps the place that it has always had.
    assert_eq!(place("junction").1, 284.78);
}

#[cfg(feature = "svg")]
#[test]
fn the_same_color_is_on_top_whichever_line_comes_first() {
    let parts = "testpoint:X at (260,300) #slate [labels=none]\nresistor:A at (240,440) #amber [orientation=down]\nresistor:B at (240,240) #amber [orientation=up]\n";
    let colors = |lines: [&str; 3], mode| {
        let source = parts.to_owned() + &lines.join("\n");
        let options = RenderOptions {
            mode,
            ..RenderOptions::default()
        };
        let svg = compile(&source).unwrap().render(options).unwrap();
        let mut all: Vec<_> = svg
            .split("schematic-token--")
            .filter_map(|s| s.split_once(" schematic-trace").map(|s| s.0.to_owned()))
            .filter(|s| s.len() < 10)
            .collect();
        all.dedup();
        all
    };
    let repeated = [
        "A.out -> X.node #blue [ortho]",
        "A.out -> B.out #blue [ortho]",
        "A.out -> X.node #emerald [ortho]",
    ];
    let looped = [
        "A.out -> X.node #emerald [ortho]",
        "X.node -> B.out #blue [ortho]",
        "B.out -> A.out #cyan [ortho]",
    ];
    for mode in [Mode::Full, Mode::EmbeddedCss, Mode::Static] {
        for [i, j, k] in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            assert_eq!(
                colors([repeated[i], repeated[j], repeated[k]], mode),
                ["blue", "emerald"]
            );
            assert_eq!(
                colors([looped[i], looped[j], looped[k]], mode),
                ["blue", "cyan", "emerald"]
            );
        }
    }
    // Without a loop the order of the lines stays, in both renderers.
    let tree = [
        "A.out -> X.node #emerald [ortho]",
        "B.out -> X.node #blue [ortho]",
        "",
    ];
    assert_eq!(colors(tree, Mode::Static), ["emerald", "blue"]);
    let plain = |lines: [&str; 3]| {
        let source = parts.to_owned() + &lines.join("\n");
        let svg = compile(&source).unwrap().to_svg().unwrap();
        let mut all: Vec<_> = svg
            .split("<g stroke=\"")
            .skip(1)
            .take(lines.iter().filter(|l| !l.is_empty()).count())
            .map(|s| s.split('"').next().unwrap().to_owned())
            .collect();
        all.dedup();
        all
    };
    let [emerald, blue] = [0, 1].map(|i| plain(tree)[i].clone());
    assert_ne!(emerald, blue);
    for [i, j, k] in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        assert_eq!(
            plain([repeated[i], repeated[j], repeated[k]]),
            [blue.clone(), emerald.clone()]
        );
    }
}

#[cfg(feature = "svg")]
#[test]
fn svg_recovery_restores_wire_declaration_order() {
    let source = "\
port:P at (100,100) #blue
port:Q at (600,100) #amber
resistor:R at (350,350) #cyan [orientation=down]
P.out -> Q.in #cyan [ortho]
P.out -> R.in #amber [ortho trunk]
P.out -> Q.in #blue [ortho]";
    let svg = compile(source)
        .unwrap()
        .render(RenderOptions {
            mode: Mode::Full,
            ..RenderOptions::default()
        })
        .unwrap();
    let recovered = parse_schematic_svg(&svg).unwrap();
    let got: Vec<_> = recovered
        .connections
        .iter()
        .map(|w| (w.line, w.color.as_str(), w.trunk))
        .collect();
    assert_eq!(
        got,
        [
            (4, "#cyan", false),
            (5, "#amber", true),
            (6, "#blue", false)
        ]
    );
    assert!(compile(&recovered.source).is_ok(), "{}", recovered.source);
}

#[test]
fn a_crossing_junction_is_deduplicated_and_uses_top_paint_color() {
    let parts = "\
resistor:A at (100,250) #amber
resistor:B at (600,250) #amber
resistor:C at (350,90) #amber [orientation=down]
resistor:D at (350,450) #amber [orientation=down]
";
    for (v_color, expected) in [("amber", "#emerald"), ("slate", "#slate")] {
        let v_line = format!("C.out -> D.in #{v_color} [ortho net=N]");
        let lines = [
            v_line.as_str(),
            "A.out -> B.in #blue [ortho net=N]",
            "A.out -> B.in #emerald [ortho net=N]",
        ];
        for [i, j, k] in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let source = format!("{parts}{}\n{}\n{}", lines[i], lines[j], lines[k]);
            let doc = compile_with(&source, parse_fence(SHEET).unwrap()).unwrap();
            let dots: Vec<_> = doc
                .wires()
                .iter()
                .flat_map(|w| w.joins.iter().map(move |&pt| (w.color, pt)))
                .collect();
            assert_eq!(dots.len(), 1, "{source}\n{dots:?}");
            assert_eq!(dots[0].0, expected, "{source}\n{dots:?}");
            assert_eq!(dots[0].1, Point { x: 350., y: 250. });
            #[cfg(feature = "svg")]
            {
                let token = expected.trim_start_matches('#');
                let full = doc
                    .render(RenderOptions {
                        mode: Mode::Full,
                        ..RenderOptions::default()
                    })
                    .unwrap();
                assert!(
                    full.contains(&format!(
                        "schematic-token--{token} schematic-node-fill schematic-junction\" fill=\"currentColor\" cx=\"350\" cy=\"250\""
                    )),
                    "{full}"
                );
                let resvg = doc.to_svg().unwrap();
                let count = resvg.matches("cx=\"350\" cy=\"250\" r=\"3\"").count();
                assert_eq!(count, 1, "{resvg}");
            }
        }
    }
}

#[cfg(feature = "svg")]
#[test]
fn a_loop_in_one_net_does_not_change_how_other_wires_are_painted() {
    let colors = |parts: &str, wires: &[&str]| {
        let source = format!("{parts}{}", wires.join("\n"));
        let doc = compile_with(&source, parse_fence(SHEET).unwrap()).unwrap();
        let svg = doc.to_svg().unwrap();
        let full = doc
            .render(RenderOptions {
                mode: Mode::Full,
                ..RenderOptions::default()
            })
            .unwrap();
        let tokens: Vec<_> = full
            .split("schematic-token--")
            .filter_map(|s| s.split_once(" schematic-trace").map(|s| s.0.to_owned()))
            .filter(|s| s.len() < 10)
            .collect();
        let plain: Vec<_> = svg
            .split("<g stroke=\"")
            .skip(1)
            .take(wires.len())
            .map(|s| s.split('"').next().unwrap().to_owned())
            .collect();
        (tokens, plain)
    };
    let mut parts = String::new();
    for (i, id) in ["A", "B", "C", "D", "E", "F"].iter().enumerate() {
        let (x, y) = ([120, 400][i % 2], 100 + 100 * (i / 2));
        parts += &format!("resistor:{id} at ({x},{y}) #slate\n");
    }
    let wires = [
        "E.out -> F.in #emerald [ortho]",
        "A.out -> B.in #slate [ortho]",
        "E.out -> F.in #cyan [ortho]",
        "C.out -> D.in #amber [ortho]",
    ];
    let (tokens, plain) = colors(&parts, &wires);
    assert_eq!(tokens, ["cyan", "slate", "emerald", "amber"]);
    // The same places, whichever line of the loop comes first.
    let swapped = [wires[2], wires[1], wires[0], wires[3]];
    assert_eq!(colors(&parts, &swapped), (tokens, plain));

    let boxes = "class:A \"A\" at (160,120) #slate\nclass:B \"B\" at (460,120) #slate\nclass:C \"C\" at (160,400) #slate\nclass:D \"D\" at (460,400) #slate\n";
    let wires = [
        "A.right -> B.left #slate [ortho association]",
        "C.right -> D.left #emerald [ortho association]",
        "C.right -> D.left #blue [ortho dependency]",
    ];
    assert_eq!(colors(boxes, &wires).0, ["slate", "blue", "emerald"]);
}

#[test]
fn a_wire_between_two_stacked_parts_is_straight() {
    // The names stand on this wire. It has no other way, so they may not refuse it.
    for (first, second) in [
        ("resistor:A \"220\"", "diode:B \"LED\""),
        ("capacitor:A \"OUTPUT VOLTAGE\"", "resistor:B \"10k\""),
        ("resistor:A", "resistor:B"),
    ] {
        for gap in [90, 95, 100, 105, 110] {
            let end = if second.starts_with("diode") {
                "anode"
            } else {
                "in"
            };
            let source = format!(
                "{first} at (200,100) #amber [orientation=down]\n{second} at (200,{}) #amber [orientation=down]\nA.out -> B.{end} #amber [ortho]",
                100 + gap
            );
            let wires = draw(&source).unwrap_or_else(|e| panic!("{source}\n{e}"));
            assert_eq!(wires[0].len(), 2, "{source}");
        }
    }
}

#[cfg(feature = "svg")]
#[test]
fn recovery_keeps_the_wires_of_each_subcircuit_together() {
    // Every instance has the same source lines, so the line cannot order them.
    let source = "subcircuit cell {\nresistor:R at (0,0) #amber\nresistor:S at (200,0) #amber\nR.out -> S.in #slate [ortho]\nR.out -> S.in #blue [ortho]\n}\ncell:U1 at (120,100)\ncell:U2 at (120,300)";
    let mut compiler = Compiler::default();
    let svg = compiler
        .compile(source)
        .unwrap()
        .render(RenderOptions {
            mode: Mode::Full,
            ..RenderOptions::default()
        })
        .unwrap();
    let wires = |svg: &str| -> Vec<_> {
        let found = parse_schematic_svg(svg).unwrap().connections;
        found.into_iter().map(|w| (w.from, w.color)).collect()
    };
    let list = |all: [(&str, &str); 4]| all.map(|(a, b)| (a.to_owned(), b.to_owned())).to_vec();
    let [a, b] = ["U1_R.out", "U2_R.out"];
    assert_eq!(
        wires(&svg),
        list([(a, "#slate"), (a, "#blue"), (b, "#slate"), (b, "#blue")])
    );
    // Without the ids of the traces, the line is all there is.
    let bare = svg.replace("-vector\"", "\"");
    assert_eq!(
        wires(&bare),
        list([(a, "#slate"), (b, "#slate"), (a, "#blue"), (b, "#blue")])
    );
}

#[test]
fn unrelated_wires_route_around_third_party_testpoint_text() {
    let source = "\
testpoint:X \"OUTPUT VOLTAGE\" at (340,220) #slate
resistor:RC at (420,80) #amber [orientation=down labels=none]
resistor:RD at (420,380) #amber [orientation=down labels=none]
RC.out -> RD.in #amber [ortho]";
    let doc = compile_with(source, parse_fence(SHEET).unwrap()).unwrap();
    assert!(
        doc.check_label_overlaps().is_empty(),
        "{:?}",
        doc.check_label_overlaps()
    );
    assert!(
        doc.wires()[0].points.len() > 2,
        "{:?}",
        doc.wires()[0].points
    );
}

#[test]
fn a_lead_turns_before_testpoint_text() {
    for (x, y, u, v) in [
        (420, 140, 420, 380),
        (420, 141, 420, 380),
        (420, 150, 420, 380),
        (420, 154, 420, 380),
        (420, 156, 420, 380),
        (420, 80, 420, 270),
        (294, 185, 550, 185),
        (120, 185, 414, 185),
    ] {
        let turn = if x == u { "orientation=down " } else { "" };
        let value = if x == u { "\"OUTPUT VOLTAGE\" " } else { "" };
        for wire in ["A.out -> B.in", "B.in -> A.out"] {
            let source = format!(
                "\
testpoint:X {value}at (340,220) #slate
resistor:A at ({x},{y}) #amber [{turn}labels=none]
resistor:B at ({u},{v}) #amber [{turn}labels=none]
{wire} #amber [ortho]"
            );
            let doc = compile_with(&source, parse_fence(SHEET).unwrap()).unwrap();
            assert!(doc.check_label_overlaps().is_empty(), "{source}");
        }
    }
}

/// Nets with loops and repeated connections: every wire ends at the centre, enters the circle along a line through it, and
/// comes to a triangle or a diamond from its back.
#[test]
fn random_nets_enter_the_circle_through_its_centre() {
    let mut state = 7_u64;
    let mut random = |n: usize| {
        state = state * 48271 % 2_147_483_647;
        state as usize % n
    };
    let (mut drawn, mut marked) = (0, 0);
    for _ in 0..300 {
        let mut s = String::new();
        let mut pins = Vec::new();
        let mut centers = Vec::new();
        for i in 0..1 + random(2) {
            let (x, y) = (80 + random(32) * 20, 80 + random(22) * 20);
            let place = ["", " [labels=none]", " [label-pos=left]"][random(3)];
            s += &format!("testpoint:T{i} at ({x},{y}) #slate{place}\n");
            pins.extend([format!("T{i}.node"), format!("T{i}.node")]);
            centers.push((x as f64, y as f64))
        }
        for i in 0..2 + random(4) {
            let (x, y) = (80 + random(32) * 20, 80 + random(22) * 20);
            let turn = ["right", "left", "up", "down"][random(4)];
            s += &format!("resistor:R{i} at ({x},{y}) #amber [orientation={turn}]\n");
            pins.push(format!("R{i}.{}", ["in", "out"][random(2)]))
        }
        let mut markers = Vec::new();
        for _ in 0..2 + random(4) {
            let (a, b) = (random(pins.len()), random(pins.len()));
            if pins[a] != pins[b] {
                let marker = ["none", "none", "diamond", "triangle", "arrow"][random(5)];
                s += &format!(
                    "{} -> {} #blue [ortho marker-end={marker}]\n",
                    pins[a], pins[b]
                );
                let long = matches!(marker, "diamond" | "triangle") && pins[b].starts_with('T');
                markers.push(long)
            }
        }
        let Ok(wires) = draw(&s) else { continue };
        drawn += 1;
        for (wire, long) in wires.iter().zip(markers) {
            if long {
                marked += 1;
                assert!(enters_back(wire, *wire.last().unwrap()), "{s}{wire:?}")
            }
            for (p, c) in wire
                .windows(2)
                .flat_map(|p| centers.iter().map(move |c| (p, c)))
            {
                let near = |a: f64, b: f64, c: f64| a.min(b) < c + 12. && a.max(b) > c - 12.;
                let inside = near(p[0].0, p[1].0, c.0) && near(p[0].1, p[1].1, c.1);
                let level = p[0].1 == p[1].1 && p[0].1 == c.1;
                let upright = p[0].0 == p[1].0 && p[0].0 == c.0;
                assert!(!inside || level || upright, "{s}{wire:?}")
            }
        }
    }
    assert!(drawn > 150 && marked > 40, "{drawn} {marked}")
}
