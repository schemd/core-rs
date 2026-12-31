use std::collections::HashMap;

use crate::Diagnostic;
use crate::sexp::Sexp;

#[derive(Debug, Clone)]
pub(crate) struct LibPin {
    pub number: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct LibSymbol {
    pub is_power: bool,
    pub extends: Option<String>,
    /// Pins grouped by unit (`0` means shared across all units).
    pub pins: Vec<(u32, LibPin)>,
}

#[derive(Debug, Clone)]
pub(crate) struct PlacedPin {
    pub number: String,
    pub name: String,
    /// Sheet-space coordinates in mm (Y-down).
    pub sheet_x: f64,
    pub sheet_y: f64,
    /// Relative vector from symbol center in sheet-space (Y-down) for side grouping.
    pub rel_x: f64,
    pub rel_y: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct PlacedSymbol {
    pub line: usize,
    pub lib_id: String,
    pub reference: String,
    pub value: String,
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub is_power: bool,
    pub pins: Vec<PlacedPin>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct WireSeg {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct SheetLabel {
    pub name: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct ParsedSchematic {
    pub title: Option<String>,
    pub symbols: Vec<PlacedSymbol>,
    pub wires: Vec<WireSeg>,
    pub junctions: Vec<(f64, f64)>,
    pub labels: Vec<SheetLabel>,
    pub subsheets: Vec<(usize, String)>,
}

pub(crate) fn parse_kicad_sch(root: &Sexp) -> Result<ParsedSchematic, Vec<Diagnostic>> {
    if root.tag() != Some("kicad_sch") {
        return Err(vec![Diagnostic::error(
            "invalid-root",
            root.line(),
            format!(
                "expected top-level '(kicad_sch ...)' S-expression, found '{}'",
                root.tag().unwrap_or("<empty>")
            ),
        )]);
    }

    let title = root
        .find("title_block")
        .and_then(|tb| tb.find("title"))
        .and_then(|t| t.str_at(1))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    // 1. Parse embedded lib_symbols table.
    let mut lib_symbols: HashMap<String, LibSymbol> = HashMap::new();
    if let Some(libs) = root.find("lib_symbols") {
        for sym in libs.find_all("symbol") {
            let Some(lib_id) = sym.str_at(1) else {
                continue;
            };
            let mut def = LibSymbol {
                is_power: sym.find("power").is_some(),
                extends: sym
                    .find("extends")
                    .and_then(|e| e.str_at(1))
                    .map(str::to_owned),
                pins: Vec::new(),
            };
            collect_symbol_pins(sym, 0, &mut def.pins);
            lib_symbols.insert(lib_id.to_owned(), def);
        }
    }

    // Resolve single/multi-hop `(extends "Parent")` inheritance inside lib_symbols.
    // Read only the original definitions while walking ancestors. Applying
    // inherited pins early can copy a grandparent twice in hash iteration order.
    let mut inherited = Vec::new();
    for (key, def) in &lib_symbols {
        if def.extends.is_none() {
            continue;
        }
        let mut chain = Vec::new();
        let mut cur = key.clone();
        while let Some(parent_short) = lib_symbols.get(&cur).and_then(|s| s.extends.clone()) {
            // In KiCad, `(extends "R")` inside `Device:R_US` refers to `Device:R` (same library prefix).
            let parent_full = if parent_short.contains(':') {
                parent_short
            } else if let Some((lib, _)) = cur.split_once(':') {
                format!("{lib}:{parent_short}")
            } else {
                parent_short
            };
            if chain.contains(&parent_full) || parent_full == *key {
                break;
            }
            chain.push(parent_full.clone());
            cur = parent_full;
        }
        if !chain.is_empty() {
            let mut inherited_pins = Vec::new();
            let mut inherited_power = false;
            for ancestor in chain.iter().rev() {
                if let Some(a) = lib_symbols.get(ancestor) {
                    inherited_power |= a.is_power;
                    inherited_pins.extend(a.pins.iter().cloned());
                }
            }
            inherited.push((key.clone(), inherited_power, inherited_pins));
        }
    }
    for (key, power, pins) in inherited {
        let target = lib_symbols.get_mut(&key).unwrap();
        target.is_power |= power;
        if target.pins.is_empty() {
            target.pins = pins;
        } else {
            for p in pins {
                if !target.pins.iter().any(|e| e.1.number == p.1.number) {
                    target.pins.push(p);
                }
            }
        }
    }

    // 2. Parse placed symbols.
    let mut symbols = Vec::new();
    for sym in root.find_all("symbol") {
        let Some(lib_id) = sym.find("lib_id").and_then(|n| n.str_at(1)) else {
            continue;
        };
        let Some(at) = sym.find("at") else {
            continue;
        };
        let (Some(sx), Some(sy)) = (at.f64_at(1), at.f64_at(2)) else {
            continue;
        };
        let angle = at.f64_at(3).unwrap_or(0.0);
        let mirror = sym.find("mirror").and_then(|m| m.str_at(1));
        let unit = sym
            .find("unit")
            .and_then(|u| u.str_at(1))
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(1);

        let mut reference = String::new();
        let mut value = String::new();
        for prop in sym.find_all("property") {
            let key = prop.str_at(1).unwrap_or("");
            let val = prop.str_at(2).unwrap_or("");
            match key {
                "Reference" => reference = val.to_owned(),
                "Value" => value = val.to_owned(),
                _ => {}
            }
        }

        let lib_def = lib_symbols.get(lib_id);
        let is_power = lib_def.is_some_and(|d| d.is_power)
            || lib_id.starts_with("power:")
            || reference.starts_with("#PWR");

        let mut pins = Vec::new();
        if let Some(def) = lib_def {
            for (pin_unit, lp) in &def.pins {
                if *pin_unit != 0 && *pin_unit != unit {
                    continue;
                }
                let (sheet_x, sheet_y, rel_x, rel_y) =
                    transform_pin(lp.x, lp.y, sx, sy, angle, mirror);
                pins.push(PlacedPin {
                    number: lp.number.clone(),
                    name: lp.name.clone(),
                    sheet_x,
                    sheet_y,
                    rel_x,
                    rel_y,
                });
            }
        }
        // If a power symbol had no embedded pin definition, place a single pin at its origin.
        if pins.is_empty() && is_power {
            pins.push(PlacedPin {
                number: "1".to_owned(),
                name: value.clone(),
                sheet_x: sx,
                sheet_y: sy,
                rel_x: 0.0,
                rel_y: 0.0,
            });
        }

        symbols.push(PlacedSymbol {
            line: sym.line(),
            lib_id: lib_id.to_owned(),
            reference,
            value,
            x: sx,
            y: sy,
            angle,
            is_power,
            pins,
        });
    }

    // 3. Parse wires.
    let mut wires = Vec::new();
    for wire in root.find_all("wire") {
        let Some(pts) = wire.find("pts") else {
            continue;
        };
        let mut coords = pts
            .find_all("xy")
            .filter_map(|xy| Some((xy.f64_at(1)?, xy.f64_at(2)?)));
        if let Some((mut x1, mut y1)) = coords.next() {
            for (x2, y2) in coords {
                wires.push(WireSeg { x1, y1, x2, y2 });
                (x1, y1) = (x2, y2);
            }
        }
    }

    // 4. Parse explicit junctions.
    let mut junctions = Vec::new();
    for j in root.find_all("junction") {
        if let Some(at) = j.find("at") {
            if let (Some(x), Some(y)) = (at.f64_at(1), at.f64_at(2)) {
                junctions.push((x, y));
            }
        }
    }

    // 5. Parse local, global, and hierarchical net labels.
    let mut labels = Vec::new();
    for tag in ["label", "global_label", "hierarchical_label"] {
        for lbl in root.find_all(tag) {
            let Some(name) = lbl.str_at(1).map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            if let Some(at) = lbl.find("at") {
                if let (Some(x), Some(y)) = (at.f64_at(1), at.f64_at(2)) {
                    labels.push(SheetLabel {
                        name: name.to_owned(),
                        x,
                        y,
                    });
                }
            }
        }
    }

    // 6. Detect hierarchical sub-sheets.
    let mut subsheets = Vec::new();
    for sh in root.find_all("sheet") {
        let name = sh
            .find_all("property")
            .find(|p| p.str_at(1) == Some("Sheetname") || p.str_at(1) == Some("Sheet name"))
            .and_then(|p| p.str_at(2))
            .unwrap_or("<sheet>")
            .to_owned();
        subsheets.push((sh.line(), name));
    }

    Ok(ParsedSchematic {
        title,
        symbols,
        wires,
        junctions,
        labels,
        subsheets,
    })
}

fn collect_symbol_pins(sym: &Sexp, current_unit: u32, out: &mut Vec<(u32, LibPin)>) {
    for pin in sym.find_all("pin") {
        let Some(at) = pin.find("at") else {
            continue;
        };
        let (Some(x), Some(y)) = (at.f64_at(1), at.f64_at(2)) else {
            continue;
        };
        let name = pin
            .find("name")
            .and_then(|n| n.str_at(1))
            .unwrap_or("~")
            .to_owned();
        let number = pin
            .find("number")
            .and_then(|n| n.str_at(1))
            .unwrap_or("")
            .to_owned();
        out.push((current_unit, LibPin { number, name, x, y }));
    }
    for sub in sym.find_all("symbol") {
        let sub_unit = sub
            .str_at(1)
            .and_then(parse_subsymbol_unit)
            .unwrap_or(current_unit);
        collect_symbol_pins(sub, sub_unit, out);
    }
}

/// Extract unit number from KiCad sub-symbol names like `"R_1_1"` or `"LM358_2_1"`.
fn parse_subsymbol_unit(name: &str) -> Option<u32> {
    let mut parts = name.rsplit('_');
    let _body_style = parts.next()?.parse::<u32>().ok()?;
    parts.next()?.parse::<u32>().ok()
}

/// Transform a KiCad library pin `(px, py)` (Y-up) into sheet coordinates (Y-down).
pub(crate) fn transform_pin(
    px: f64,
    py: f64,
    sx: f64,
    sy: f64,
    angle_deg: f64,
    mirror: Option<&str>,
) -> (f64, f64, f64, f64) {
    let (mx, my) = match mirror {
        Some("x") => (px, -py),
        Some("y") => (-px, py),
        _ => (px, py),
    };
    let rad = angle_deg.to_radians();
    let (sin, cos) = rad.sin_cos();
    let rx = mx * cos - my * sin;
    let ry = mx * sin + my * cos;
    // Library Y is up; sheet Y is down.
    let rel_x = rx;
    let rel_y = -ry;
    (sx + rel_x, sy + rel_y, rel_x, rel_y)
}

#[test]
fn multilevel_inheritance_reads_each_original_definition_once() {
    let root = crate::sexp::parse(
        r#"(kicad_sch
        (lib_symbols
            (symbol "D:Base" (pin passive line (at 0 0) (number "1")))
            (symbol "D:Mid" (extends "Base") (pin passive line (at 1 1) (number "2")))
            (symbol "D:Leaf" (extends "Mid")))
        (symbol (lib_id "D:Leaf") (at 10 10)))"#,
    )
    .unwrap();
    let sheet = parse_kicad_sch(&root).unwrap();
    let pins = &sheet.symbols[0].pins;
    assert_eq!(pins.len(), 2);
    assert_eq!(pins[0].number, "1");
    assert_eq!(pins[1].number, "2");
}
