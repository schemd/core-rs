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
