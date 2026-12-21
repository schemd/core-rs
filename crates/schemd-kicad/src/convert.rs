use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

use schemd_core::{
    AmplifierType, CapacitorType, Compiler, ComponentKind, DiodeType, Document, Orientation,
    ResistorType, SchematicBuilder, SemanticColor, SourceType, SwitchType, TransistorType,
};

use crate::netlist::{KicadNet, extract_nets, is_ground_name};
use crate::parse::{ParsedSchematic, PlacedPin, PlacedSymbol, parse_kicad_sch};
use crate::sexp;
use crate::{Diagnostic, Error, ImportOptions, ImportOutput, LayoutMode, sanitize_schemd_ident};

#[derive(Debug, Clone)]
enum MappedKind {
    Resistor(ResistorType),
    Capacitor(CapacitorType),
    Inductor,
    Transformer,
    Diode(DiodeType),
    Transistor(TransistorType),
    Source(SourceType),
    Amplifier(AmplifierType),
    Switch(SwitchType),
    Protection(&'static str),
    Resonator(&'static str),
    Load(&'static str),
    Ic {
        left: Vec<String>,
        right: Vec<String>,
        top: Vec<String>,
        bottom: Vec<String>,
    },
}

struct MappedSymbol {
    schemd_id: String,
    kind: MappedKind,
    label: String,
    orientation: Orientation,
    /// Map from KiCad pin index (`sym.pins[pi]`) to canonical `schemd` port name.
    pin_ports: Vec<String>,
    kicad_x: f64,
    kicad_y: f64,
}

/// Import a KiCad 6/7/8/9 `.kicad_sch` schematic into a typed
/// [`schemd_core::SchematicAst`] and canonical `schemd` DSL source.
pub fn import_kicad_sch(source: &str, opts: &ImportOptions) -> Result<ImportOutput, Error> {
    let root = sexp::parse(source).map_err(|d| Error::Diagnostics(vec![d]))?;
    let parsed = parse_kicad_sch(&root).map_err(Error::Diagnostics)?;

    let mut warnings = Vec::new();
    let mut errors = Vec::new();

    for (line, name) in &parsed.subsheets {
        let diag = Diagnostic::warning(
            "unsupported-sheet",
            *line,
            format!("hierarchical sub-sheet '{name}' is not expanded"),
        )
        .with_hint("flatten hierarchical sheets or import each sheet individually");
        if opts.strict {
            errors.push(Diagnostic {
                severity: crate::Severity::Error,
                ..diag
            });
        } else {
            warnings.push(diag);
        }
    }

    let nets = extract_nets(&parsed);

    // Map every non-power KiCad symbol into a schemd component + port table.
    let mut used_ids: BTreeSet<String> = BTreeSet::new();
    let mut sym_map: HashMap<usize, MappedSymbol> = HashMap::new();
    let mut ordered_syms: Vec<usize> = Vec::new();

    for (si, sym) in parsed.symbols.iter().enumerate() {
        if sym.is_power {
            continue;
        }
        let mapped = map_symbol(sym, &mut used_ids, opts.strict, &mut warnings, &mut errors);
        if let Some(m) = mapped {
            sym_map.insert(si, m);
            ordered_syms.push(si);
        }
    }

    if !errors.is_empty() {
        return Err(Error::Diagnostics(errors));
    }
    if ordered_syms.is_empty() {
        return Err(Error::Diagnostics(vec![Diagnostic::error(
            "empty-schematic",
            0,
            "KiCad schematic contains no importable components",
        )]));
    }

    // Determine coordinate mapping when preserving KiCad layout.
    let mut scale = if opts.scale.is_finite() && opts.scale > 0.0 {
        opts.scale
    } else {
        10.0
    };
    if opts.layout == LayoutMode::Preserve {
        scale = compute_safe_scale(&ordered_syms, &sym_map, scale);
    }

    // Attempt build (if Preserve mode hits a geometric overlap with large ICs, bump scale up to 3 times).
    let max_attempts = if opts.layout == LayoutMode::Preserve && opts.verify_topology {
        4
    } else {
        1
    };

    let mut last_result = None;
    for attempt in 0..max_attempts {
        let cur_scale = scale * 1.5_f64.powi(attempt);
        let (ast, expected_groups) = build_ast(
            &parsed,
            &ordered_syms,
            &sym_map,
            &nets,
            opts,
            cur_scale,
            &used_ids,
        );
        let dsl = ast.to_dsl();

        if !opts.verify_topology {
            return Ok(ImportOutput {
                dsl,
                ast,
                warnings,
                verified: false,
            });
        }

        let mut compiler = Compiler::default();
        match compiler.compile(&dsl) {
            Ok(doc) => {
                let actual = canonical_groups_from_doc(&doc);
                if expected_groups != actual {
                    return Err(Error::Diagnostics(vec![Diagnostic::error(
                        "topology-mismatch",
                        0,
                        format!(
                            "imported schemd netlist does not match KiCad connectivity (expected {} nets, got {})",
                            expected_groups.len(),
                            actual.len()
                        ),
                    )]));
                }
                return Ok(ImportOutput {
                    dsl,
                    ast,
                    warnings,
                    verified: true,
                });
            }
            Err(err) if err.code == schemd_core::Code::Geometry && attempt + 1 < max_attempts => {
                last_result = Some(err);
                continue;
            }
            Err(err) => return Err(Error::Schemd(err)),
        }
    }

    Err(Error::Schemd(last_result.unwrap()))
}

fn build_ast(
    parsed: &ParsedSchematic,
    ordered_syms: &[usize],
    sym_map: &HashMap<usize, MappedSymbol>,
    nets: &[KicadNet],
    opts: &ImportOptions,
    scale: f64,
    base_used_ids: &BTreeSet<String>,
) -> (schemd_core::SchematicAst, BTreeSet<Vec<(String, String)>>) {
    let mut used_ids = base_used_ids.clone();
    let title = opts
        .title
        .clone()
        .or_else(|| parsed.title.clone())
        .unwrap_or_else(|| "Imported KiCad schematic".to_owned());

    let (min_x, min_y) = ordered_syms
        .iter()
        .map(|si| &sym_map[si])
        .fold((f64::INFINITY, f64::INFINITY), |(mx, my), m| {
            (mx.min(m.kicad_x), my.min(m.kicad_y))
        });
    let max_y = ordered_syms
        .iter()
        .map(|si| sym_map[si].kicad_y)
        .fold(f64::NEG_INFINITY, f64::max);

    let map_xy = |kx: f64, ky: f64| -> (f64, f64) {
        let x = ((kx - min_x) * scale + 120.0).round();
        let y = ((ky - min_y) * scale + 120.0).round();
        (x, y)
    };

    let mut builder = SchematicBuilder::new()
        .title(title)
        .standard(opts.standard)
        .auto_bounds();

    for &si in ordered_syms {
        let m = &sym_map[&si];
        let pos = (opts.layout == LayoutMode::Preserve).then(|| map_xy(m.kicad_x, m.kicad_y));
        builder = emit_mapped_component(builder, m, pos);
    }

    // Track expected net groups and emit wires + deduplicated ground/power symbols.
    let mut expected_groups: BTreeSet<Vec<(String, String)>> = BTreeSet::new();
    let mut used_net_names: BTreeSet<String> = BTreeSet::new();
    let mut power_slot = 0usize;
    let mut gnd_slot = 0usize;

    for net in nets {
        let mut terms: Vec<(String, String)> = Vec::new();
        for &(si, pi) in &net.terminals {
            if let Some(m) = sym_map.get(&si) {
                if let Some(port) = m.pin_ports.get(pi) {
                    terms.push((m.schemd_id.clone(), port.clone()));
                }
            }
        }
        terms.sort();
        terms.dedup();
        if terms.is_empty() {
            continue;
        }

        if net.is_ground {
            let gid = unique_id("GND", "G", &mut used_ids);
            let gx = 120.0 + (gnd_slot as f64) * 140.0;
            let gy = ((max_y - min_y) * scale + 280.0).round();
            gnd_slot += 1;
            builder = builder.ground(&gid, |mut c| {
                c = c.color(SemanticColor::Slate);
                if opts.layout == LayoutMode::Preserve {
                    c = c.at(gx, gy);
                }
                c
            });
            terms.insert(0, (gid, "in".to_owned()));
        } else if let Some(rail) = &net.power_rail {
            let pid = unique_id(rail, "PWR", &mut used_ids);
            let ptype = infer_power_type(rail);
            let px = 120.0 + (power_slot as f64) * 140.0;
            let py = 30.0;
            power_slot += 1;
            builder = builder.component(ComponentKind::Power, &pid, |mut c| {
                c = c
                    .label(rail.clone())
                    .color(SemanticColor::Blue)
                    .option("type", ptype);
                if opts.layout == LayoutMode::Preserve {
                    c = c.at(px, py);
                }
                c
            });
            terms.insert(0, (pid, "in".to_owned()));
        }

        if terms.len() < 2 {
            continue;
        }

        let mut canonical = terms.clone();
        canonical.sort();
        canonical.dedup();
        expected_groups.insert(canonical);

        let wire_net_attr = net.name.as_deref().and_then(|raw| {
            if is_ground_name(raw) {
                return None;
            }
            let clean = sanitize_schemd_ident(raw, "n_");
            if used_net_names.insert(clean.clone()) {
                Some(clean)
            } else {
                None
            }
        });
        let color = if net.is_ground {
            SemanticColor::Slate
        } else if net.power_rail.is_some() {
            SemanticColor::Blue
        } else {
            SemanticColor::Amber
        };

        for pair in terms.windows(2) {
            let (a_id, a_port) = &pair[0];
            let (b_id, b_port) = &pair[1];
            if a_id == b_id && a_port == b_port {
                continue;
            }
            let net_opt = wire_net_attr.clone();
            builder = builder.wire(
                (a_id.as_str(), a_port.as_str()),
                (b_id.as_str(), b_port.as_str()),
                |mut w| {
                    w = w.ortho().color(color);
                    if let Some(n) = net_opt {
                        w = w.net(n);
                    }
                    w
                },
            );
        }
    }

    (builder.build_ast(), expected_groups)
}

fn emit_mapped_component(
    builder: SchematicBuilder,
    m: &MappedSymbol,
    pos: Option<(f64, f64)>,
) -> SchematicBuilder {
    let apply_common =
        |mut c: schemd_core::ComponentBuilder, color: SemanticColor, with_orient: bool| {
            if !m.label.is_empty() {
                c = c.label(m.label.clone());
            }
            c = c.color(color);
            if with_orient && m.orientation != Orientation::Right {
                c = c.orientation(m.orientation);
            }
            if let Some((x, y)) = pos {
                c = c.at(x, y);
            }
            c
        };

    match &m.kind {
        MappedKind::Resistor(rt) => builder.resistor(&m.schemd_id, |c| {
            let mut c = apply_common(c, SemanticColor::Amber, true);
            if *rt != ResistorType::Fixed {
                c = c.resistor_type(*rt);
            }
            c
        }),
        MappedKind::Capacitor(ct) => builder.capacitor(&m.schemd_id, |c| {
            let mut c = apply_common(c, SemanticColor::Cyan, true);
            if *ct != CapacitorType::Fixed {
                c = c.capacitor_type(*ct);
            }
            c
        }),
        MappedKind::Inductor => builder.inductor(&m.schemd_id, |c| {
            apply_common(c, SemanticColor::Purple, true)
        }),
        MappedKind::Transformer => builder.transformer(&m.schemd_id, |c| {
            apply_common(c, SemanticColor::Purple, true)
        }),
        MappedKind::Diode(dt) => builder.diode(&m.schemd_id, |c| {
            let mut c = apply_common(c, SemanticColor::Blue, true);
            if *dt != DiodeType::Standard {
                c = c.diode_type(*dt);
            }
            c
        }),
        MappedKind::Transistor(tt) => builder.transistor(&m.schemd_id, |c| {
            apply_common(c, SemanticColor::Emerald, true).transistor_type(*tt)
        }),
        MappedKind::Source(st) => builder.source(&m.schemd_id, |c| {
            apply_common(c, SemanticColor::Blue, true).source_type(*st)
        }),
        MappedKind::Amplifier(at) => {
            builder.component(ComponentKind::Amplifier, &m.schemd_id, |c| {
                let mut c = apply_common(c, SemanticColor::Blue, true);
                if *at != AmplifierType::Opamp {
                    c = c.option("type", at.as_str());
                }
                c
            })
        }
        MappedKind::Switch(st) => builder.switch(&m.schemd_id, |c| {
            apply_common(c, SemanticColor::Slate, true).switch_type(*st)
        }),
        MappedKind::Protection(ty) => {
            builder.component(ComponentKind::Protection, &m.schemd_id, |c| {
                apply_common(c, SemanticColor::Amber, true).option("type", *ty)
            })
        }
        MappedKind::Resonator(ty) => {
            builder.component(ComponentKind::Resonator, &m.schemd_id, |c| {
                apply_common(c, SemanticColor::Purple, true).option("type", *ty)
            })
        }
        MappedKind::Load(ty) => builder.component(ComponentKind::Load, &m.schemd_id, |c| {
            apply_common(c, SemanticColor::Amber, true).option("type", *ty)
        }),
        MappedKind::Ic {
            left,
            right,
            top,
            bottom,
        } => builder.ic(&m.schemd_id, |c| {
            let mut c = apply_common(c, SemanticColor::Blue, false);
            if !left.is_empty() {
                c = c.option("left", left.join(","));
            }
            if !right.is_empty() {
                c = c.option("right", right.join(","));
            }
            if !top.is_empty() {
                c = c.option("top", top.join(","));
            }
            if !bottom.is_empty() {
                c = c.option("bottom", bottom.join(","));
            }
            c
        }),
    }
}

fn map_symbol(
    sym: &PlacedSymbol,
    used_ids: &mut BTreeSet<String>,
    strict: bool,
    warnings: &mut Vec<Diagnostic>,
    errors: &mut Vec<Diagnostic>,
) -> Option<MappedSymbol> {
    if sym.pins.is_empty() {
        let diag = Diagnostic::warning(
            "pinless-symbol",
            sym.line,
            format!(
                "KiCad symbol {} ({}) has no pin definitions in lib_symbols; skipped",
                sym.reference, sym.lib_id
            ),
        );
        if strict {
            errors.push(Diagnostic {
                severity: crate::Severity::Error,
                ..diag
            });
        } else {
            warnings.push(diag);
        }
        return None;
    }

    let (lib, name) = sym
        .lib_id
        .split_once(':')
        .unwrap_or(("", sym.lib_id.as_str()));
    let lib_l = lib.to_ascii_lowercase();
    let name_l = name.to_ascii_lowercase();
    let ref_l = sym.reference.to_ascii_lowercase();
    let label = clean_kicad_value(&sym.value, &sym.reference);

    // 1. Resistors (2-pin)
    if sym.pins.len() == 2
        && ((lib_l == "device"
            && (name_l == "r"
                || name_l.starts_with("r_")
                || name_l.starts_with("thermistor")
                || name_l.starts_with("varistor")))
            || ref_l.starts_with('r') && name_l == "r")
    {
        let rt = if name_l.contains("photo") || name_l.contains("ldr") {
            ResistorType::Ldr
        } else if name_l.contains("thermistor") {
            ResistorType::Thermistor
        } else if name_l.contains("variable") || name_l.contains("trim") {
            ResistorType::Variable
        } else if name_l.contains("potentiometer") {
            ResistorType::Potentiometer
        } else {
            ResistorType::Fixed
        };
        let id = unique_id(&sym.reference, "R", used_ids);
        let orient = two_pin_orientation(&sym.pins[0], &sym.pins[1]);
        return Some(MappedSymbol {
            schemd_id: id,
            kind: MappedKind::Resistor(rt),
            label,
            orientation: orient,
            pin_ports: vec!["in".to_owned(), "out".to_owned()],
            kicad_x: sym.x,
            kicad_y: sym.y,
        });
    }

    // 2. Capacitors (2-pin)
    if sym.pins.len() == 2
        && lib_l == "device"
        && (name_l == "c"
            || name_l.starts_with("c_")
            || name_l == "cp"
            || name_l.starts_with("cp1"))
    {
        let ct = if name_l.contains("polarized") || name_l.starts_with("cp") {
            CapacitorType::Polarized
        } else if name_l.contains("variable") || name_l.contains("trim") {
            CapacitorType::Variable
        } else {
            CapacitorType::Fixed
        };
        let id = unique_id(&sym.reference, "C", used_ids);
        let orient = two_pin_orientation(&sym.pins[0], &sym.pins[1]);
        return Some(MappedSymbol {
            schemd_id: id,
            kind: MappedKind::Capacitor(ct),
            label,
            orientation: orient,
            pin_ports: vec!["in".to_owned(), "out".to_owned()],
            kicad_x: sym.x,
            kicad_y: sym.y,
        });
    }

    // 3. Inductors (2-pin)
    if sym.pins.len() == 2 && lib_l == "device" && (name_l == "l" || name_l.starts_with("l_")) {
        let id = unique_id(&sym.reference, "L", used_ids);
        let orient = two_pin_orientation(&sym.pins[0], &sym.pins[1]);
        return Some(MappedSymbol {
            schemd_id: id,
            kind: MappedKind::Inductor,
            label,
            orientation: orient,
            pin_ports: vec!["in".to_owned(), "out".to_owned()],
            kicad_x: sym.x,
            kicad_y: sym.y,
        });
    }

    // 4. Two-winding transformers (4-pin)
    if sym.pins.len() == 4 && name_l.contains("transformer") {
        let id = unique_id(&sym.reference, "T", used_ids);
        let ports = vec![
            "primary-in".to_owned(),
            "primary-out".to_owned(),
            "secondary-in".to_owned(),
            "secondary-out".to_owned(),
        ];
        return Some(MappedSymbol {
            schemd_id: id,
            kind: MappedKind::Transformer,
            label,
            orientation: angle_to_orientation(sym.angle),
            pin_ports: ports,
            kicad_x: sym.x,
            kicad_y: sym.y,
        });
    }

    // 5. Diodes & LEDs (2-pin)
    if sym.pins.len() == 2
        && ((lib_l == "device"
            && (name_l == "d"
                || name_l.starts_with("d_")
                || name_l == "led"
                || name_l.starts_with("led_")))
            || lib_l == "diode")
    {
        let dt = if name_l.contains("schottky") {
            DiodeType::Schottky
        } else if name_l.contains("zener") {
            DiodeType::Zener
        } else if name_l.contains("photo") {
            DiodeType::Photodiode
        } else if name_l.contains("led") {
            DiodeType::Led
        } else if name_l.contains("capacitance") || name_l.contains("varactor") {
            DiodeType::Varactor
        } else {
            DiodeType::Standard
        };
        let (a_idx, k_idx) = match_diode_pins(&sym.pins);
        let mut pin_ports = vec![String::new(); 2];
        pin_ports[a_idx] = "anode".to_owned();
        pin_ports[k_idx] = "cathode".to_owned();
        let id = unique_id(&sym.reference, "D", used_ids);
        let orient = two_pin_orientation(&sym.pins[a_idx], &sym.pins[k_idx]);
        return Some(MappedSymbol {
            schemd_id: id,
            kind: MappedKind::Diode(dt),
            label,
            orientation: orient,
            pin_ports,
            kicad_x: sym.x,
            kicad_y: sym.y,
        });
    }

    // 6. Transistors (3-pin BJT / MOSFET / JFET)
    if sym.pins.len() == 3
        && (name_l.starts_with("q_")
            || lib_l.starts_with("transistor_bjt")
            || lib_l.starts_with("transistor_fet"))
    {
        let is_fet =
            name_l.contains("mos") || name_l.contains("fet") || lib_l.starts_with("transistor_fet");
        let tty = if name_l.contains("pmos") {
            TransistorType::Pmos
        } else if name_l.contains("nmos") {
            TransistorType::Nmos
        } else if name_l.contains("pjfet") {
            TransistorType::Pjfet
        } else if name_l.contains("njfet") {
            TransistorType::Njfet
        } else if name_l.contains("pnp") {
            TransistorType::Pnp
        } else if is_fet {
            TransistorType::Nmos
        } else {
            TransistorType::Npn
        };
        if let Some(pin_ports) = match_transistor_pins(&sym.pins, is_fet) {
            let id = unique_id(&sym.reference, "Q", used_ids);
            return Some(MappedSymbol {
                schemd_id: id,
                kind: MappedKind::Transistor(tty),
                label,
                orientation: angle_to_orientation(sym.angle),
                pin_ports,
                kicad_x: sym.x,
                kicad_y: sym.y,
            });
        }
    }

    // 7. Independent sources & batteries (2-pin)
    if sym.pins.len() == 2
        && (name_l.starts_with("battery")
            || lib_l == "simulation_spice"
                && matches!(name_l.as_str(), "vdc" | "vsin" | "vpulse" | "idc" | "isin"))
    {
        let st = match name_l.as_str() {
            "vsin" => SourceType::VoltageAc,
            "vpulse" => SourceType::VoltagePulse,
            "idc" => SourceType::CurrentDc,
            "isin" => SourceType::CurrentAc,
            n if n.starts_with("battery") => SourceType::Battery,
            _ => SourceType::VoltageDc,
        };
        let (p_idx, n_idx) = match_source_pins(&sym.pins);
        let mut pin_ports = vec![String::new(); 2];
        pin_ports[p_idx] = "positive".to_owned();
        pin_ports[n_idx] = "negative".to_owned();
        let id = unique_id(&sym.reference, "V", used_ids);
        let orient = two_pin_orientation(&sym.pins[n_idx], &sym.pins[p_idx]);
        return Some(MappedSymbol {
            schemd_id: id,
            kind: MappedKind::Source(st),
            label,
            orientation: orient,
            pin_ports,
            kicad_x: sym.x,
            kicad_y: sym.y,
        });
    }

    // 8. Op-amps / comparators (3-pin or 5-pin single unit)
    if (sym.pins.len() == 3 || sym.pins.len() == 5)
        && (lib_l.contains("amplifier_operational")
            || lib_l.contains("comparator")
            || name_l.contains("opamp"))
    {
        if let Some(pin_ports) = match_opamp_pins(&sym.pins) {
            let at = if lib_l.contains("comparator") {
                AmplifierType::Comparator
            } else {
                AmplifierType::Opamp
            };
            let id = unique_id(&sym.reference, "U", used_ids);
            return Some(MappedSymbol {
                schemd_id: id,
                kind: MappedKind::Amplifier(at),
                label,
                orientation: angle_to_orientation(sym.angle),
                pin_ports,
                kicad_x: sym.x,
                kicad_y: sym.y,
            });
        }
    }

    // 9. Switches (2-pin SPST / Push)
    if sym.pins.len() == 2 && (lib_l == "switch" || name_l.starts_with("sw_")) {
        let st = if name_l.contains("push") {
            SwitchType::Pushbutton
        } else {
            SwitchType::Spst
        };
        let id = unique_id(&sym.reference, "SW", used_ids);
        let orient = two_pin_orientation(&sym.pins[0], &sym.pins[1]);
        return Some(MappedSymbol {
            schemd_id: id,
            kind: MappedKind::Switch(st),
            label,
            orientation: orient,
            pin_ports: vec!["in".to_owned(), "out".to_owned()],
            kicad_x: sym.x,
            kicad_y: sym.y,
        });
    }

    // 10. Fuse / Crystal / Lamp / Speaker / Motor (2-pin)
    if sym.pins.len() == 2 && lib_l == "device" {
        let id_and_kind = if name_l.starts_with("fuse") {
            Some(("F", MappedKind::Protection("fuse")))
        } else if name_l.starts_with("crystal") {
            Some(("Y", MappedKind::Resonator("crystal")))
        } else if name_l.starts_with("resonator") {
            Some(("Y", MappedKind::Resonator("ceramic")))
        } else if name_l.starts_with("lamp") {
            Some(("LA", MappedKind::Load("lamp")))
        } else if name_l.starts_with("speaker") {
            Some(("LS", MappedKind::Load("speaker")))
        } else if name_l.starts_with("buzzer") {
            Some(("BZ", MappedKind::Load("buzzer")))
        } else if name_l.starts_with("motor") {
            Some(("M", MappedKind::Load("motor")))
        } else {
            None
        };
        if let Some((prefix, kind)) = id_and_kind {
            let id = unique_id(&sym.reference, prefix, used_ids);
            let orient = two_pin_orientation(&sym.pins[0], &sym.pins[1]);
            return Some(MappedSymbol {
                schemd_id: id,
                kind,
                label,
                orientation: orient,
                pin_ports: vec!["in".to_owned(), "out".to_owned()],
                kicad_x: sym.x,
                kicad_y: sym.y,
            });
        }
    }

    // 11. Generic fallback: map any other symbol (IC, MCU, connector, custom symbol)
    // to a schemd `ic` block with pins placed on their actual geometric sides.
    if strict {
        errors.push(
            Diagnostic::error(
                "unmapped-symbol",
                sym.line,
                format!(
                    "symbol {} ({}) has no native schemd primitive mapping",
                    sym.reference, sym.lib_id
                ),
            )
            .with_hint("disable strict mode to import unknown symbols as generic IC blocks"),
        );
        return None;
    }

    let id = unique_id(&sym.reference, "U", used_ids);
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut top = Vec::new();
    let mut bottom = Vec::new();
    let mut used_pins = BTreeSet::new();
    let mut pin_ports = Vec::with_capacity(sym.pins.len());

    for (pi, pin) in sym.pins.iter().enumerate() {
        let raw_pin = if !pin.name.is_empty() && pin.name != "~" {
            pin.name.as_str()
        } else if !pin.number.is_empty() {
            pin.number.as_str()
        } else {
            "P"
        };
        let port = sanitize_ic_pin(raw_pin, pi + 1, &mut used_pins);
        if pin.rel_x.abs() >= pin.rel_y.abs() {
            if pin.rel_x <= 0.0 {
                left.push(port.clone());
            } else {
                right.push(port.clone());
            }
        } else if pin.rel_y <= 0.0 {
            top.push(port.clone());
        } else {
            bottom.push(port.clone());
        }
        pin_ports.push(port);
    }

    let ic_label = if !label.is_empty() {
        label
    } else {
        name.to_owned()
    };

    Some(MappedSymbol {
        schemd_id: id,
        kind: MappedKind::Ic {
            left,
            right,
            top,
            bottom,
        },
        label: ic_label,
        orientation: Orientation::Right,
        pin_ports,
        kicad_x: sym.x,
        kicad_y: sym.y,
    })
}

fn match_diode_pins(pins: &[PlacedPin]) -> (usize, usize) {
    for (i, p) in pins.iter().enumerate() {
        let n = p.name.to_ascii_lowercase();
        if n == "a" || n == "anode" || p.number == "2" && pins[1 - i].name.eq_ignore_ascii_case("k")
        {
            return (i, 1 - i);
        }
        if n == "k" || n == "cathode" {
            return (1 - i, i);
        }
    }
    // KiCad Device:D convention: pin 1 = K, pin 2 = A.
    if pins[0].number == "1" && pins[1].number == "2" {
        (1, 0)
    } else {
        (0, 1)
    }
}

fn match_source_pins(pins: &[PlacedPin]) -> (usize, usize) {
    for (i, p) in pins.iter().enumerate() {
        let n = p.name.to_ascii_lowercase();
        if n == "+" || n == "pos" || n == "positive" {
            return (i, 1 - i);
        }
        if n == "-" || n == "neg" || n == "negative" {
            return (1 - i, i);
        }
    }
    // KiCad Battery / VDC convention: pin 1 = +, pin 2 = -.
    if pins[0].number == "2" && pins[1].number == "1" {
        (1, 0)
    } else {
        (0, 1)
    }
}

fn match_transistor_pins(pins: &[PlacedPin], is_fet: bool) -> Option<Vec<String>> {
    let mut out = vec![String::new(); 3];
    let mut assigned = [false; 3];
    for (i, p) in pins.iter().enumerate() {
        let n = p.name.to_ascii_lowercase();
        let slot = if is_fet {
            if n == "d" || n == "drain" {
                Some(("drain", 0))
            } else if n == "g" || n == "gate" {
                Some(("gate", 1))
            } else if n == "s" || n == "source" {
                Some(("source", 2))
            } else {
                None
            }
        } else if n == "c" || n == "collector" {
            Some(("collector", 0))
        } else if n == "b" || n == "base" {
            Some(("base", 1))
        } else if n == "e" || n == "emitter" {
            Some(("emitter", 2))
        } else {
            None
        };
        if let Some((port, idx)) = slot {
            if !assigned[idx] {
                assigned[idx] = true;
                out[i] = port.to_owned();
            }
        }
    }
    if assigned.iter().all(|&b| b) {
        Some(out)
    } else {
        None
    }
}

fn match_opamp_pins(pins: &[PlacedPin]) -> Option<Vec<String>> {
    let mut out = vec![String::new(); pins.len()];
    let mut has_pos = false;
    let mut has_neg = false;
    let mut has_out = false;
    let mut has_vp = false;
    let mut has_vm = false;

    for (i, p) in pins.iter().enumerate() {
        let n = p.name.trim().to_ascii_lowercase();
        if (n == "+" || n == "in+" || n == "vp" || n == "non-inverting") && !has_pos {
            has_pos = true;
            out[i] = "positive".to_owned();
        } else if (n == "-" || n == "in-" || n == "vn" || n == "inverting") && !has_neg {
            has_neg = true;
            out[i] = "negative".to_owned();
        } else if (n == "v+" || n == "vcc" || n == "vdd") && !has_vp {
            has_vp = true;
            out[i] = "v+".to_owned();
        } else if (n == "v-" || n == "vee" || n == "vss") && !has_vm {
            has_vm = true;
            out[i] = "v-".to_owned();
        } else if (n == "out" || n == "vo" || n == "~" || n.is_empty()) && !has_out {
            has_out = true;
            out[i] = "out".to_owned();
        }
    }
    if has_pos && has_neg && has_out && out.iter().all(|s| !s.is_empty()) {
        Some(out)
    } else {
        None
    }
}

fn two_pin_orientation(p_in: &PlacedPin, p_out: &PlacedPin) -> Orientation {
    let dx = p_out.sheet_x - p_in.sheet_x;
    let dy = p_out.sheet_y - p_in.sheet_y;
    if dx.abs() >= dy.abs() {
        if dx >= 0.0 {
            Orientation::Right
        } else {
            Orientation::Left
        }
    } else if dy >= 0.0 {
        Orientation::Down
    } else {
        Orientation::Up
    }
}

fn angle_to_orientation(angle_deg: f64) -> Orientation {
    let norm = ((angle_deg % 360.0) + 360.0) % 360.0;
    if (45.0..135.0).contains(&norm) {
        Orientation::Up
    } else if (135.0..225.0).contains(&norm) {
        Orientation::Left
    } else if (225.0..315.0).contains(&norm) {
        Orientation::Down
    } else {
        Orientation::Right
    }
}

fn compute_safe_scale(
    ordered_syms: &[usize],
    sym_map: &HashMap<usize, MappedSymbol>,
    base_scale: f64,
) -> f64 {
    let mut min_dist = f64::INFINITY;
    for (i, &si) in ordered_syms.iter().enumerate() {
        let a = &sym_map[&si];
        for &sj in &ordered_syms[i + 1..] {
            let b = &sym_map[&sj];
            let dx = a.kicad_x - b.kicad_x;
            let dy = a.kicad_y - b.kicad_y;
            let d = dx.hypot(dy);
            if d > 1e-3 {
                min_dist = min_dist.min(d);
            }
        }
    }
    if min_dist.is_finite() && min_dist * base_scale < 120.0 {
        (120.0 / min_dist).min(base_scale * 4.0)
    } else {
        base_scale
    }
}

fn infer_power_type(rail: &str) -> &'static str {
    let u = rail.to_ascii_uppercase();
    if u.contains("VDD") {
        "vdd"
    } else if u.contains("VSS") {
        "vss"
    } else if u.starts_with('-') || u.contains("VEE") {
        "negative"
    } else if u.starts_with('+') {
        "positive"
    } else {
        "vcc"
    }
}

fn clean_kicad_value(value: &str, reference: &str) -> String {
    let v = value.trim();
    if v.is_empty() || v == "~" || v.eq_ignore_ascii_case(reference) {
        String::new()
    } else {
        v.to_owned()
    }
}

fn unique_id(raw: &str, prefix: &str, used: &mut BTreeSet<String>) -> String {
    let base = sanitize_schemd_ident(raw, prefix);
    if used.insert(base.clone()) {
        return base;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}_{n}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

fn sanitize_ic_pin(raw: &str, index: usize, used: &mut BTreeSet<String>) -> String {
    let mut base = sanitize_schemd_ident(raw, "P");
    if matches!(base.as_str(), "in" | "out") {
        base = format!("p_{base}");
    }
    if base.is_empty() {
        base = format!("P{index}");
    }
    if used.insert(base.clone()) {
        return base;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}_{n}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

fn canonical_groups_from_doc(doc: &Document<'_>) -> BTreeSet<Vec<(String, String)>> {
    let comps = doc.components();
    let mut groups = BTreeSet::new();
    for net in doc.nets() {
        let mut terms: Vec<(String, String)> = net
            .terminals
            .iter()
            .map(|t| (comps[t.component].id.to_owned(), t.port.to_owned()))
            .collect();
        terms.sort();
        terms.dedup();
        if terms.len() >= 2 {
            groups.insert(terms);
        }
    }
    groups
}

/// Compile `schemd` DSL source and export a KiCad S-expression netlist (`.net`).
pub fn export_kicad_netlist(source: &str) -> Result<String, Error> {
    let mut compiler = Compiler::default();
    let doc = compiler.compile(source)?;
    Ok(export_kicad_netlist_document(&doc))
}

/// Export a KiCad S-expression netlist (`.net`, version E) from a compiled
/// [`schemd_core::Document`].
#[must_use]
pub fn export_kicad_netlist_document(doc: &Document<'_>) -> String {
    let mut out = String::new();
    writeln!(out, "(export (version \"E\")").unwrap();
    writeln!(out, "  (design").unwrap();
    writeln!(out, "    (source {})", sexp_quote(doc.title())).unwrap();
    writeln!(
        out,
        "    (tool \"schemd-kicad {}\")",
        env!("CARGO_PKG_VERSION")
    )
    .unwrap();
    writeln!(out, "  )").unwrap();

    writeln!(out, "  (components").unwrap();
    for c in doc.components() {
        if matches!(
            c.kind,
            "ground" | "power" | "junction" | "port" | "testpoint"
        ) {
            continue;
        }
        let val = if c.label.is_empty() { c.kind } else { c.label };
        writeln!(out, "    (comp (ref {})", sexp_quote(c.id)).unwrap();
        writeln!(out, "      (value {})", sexp_quote(val)).unwrap();
        writeln!(
            out,
            "      (libsource (lib \"schemd\") (part {}))",
            sexp_quote(c.kind)
        )
        .unwrap();
        writeln!(out, "    )").unwrap();
    }
    writeln!(out, "  )").unwrap();

    writeln!(out, "  (nets").unwrap();
    let comps = doc.components();
    for (idx, net) in doc.nets().iter().enumerate() {
        let code = idx + 1;
        let is_gnd = net
            .terminals
            .iter()
            .any(|t| comps[t.component].kind == "ground");
        let name = if is_gnd {
            "GND".to_owned()
        } else if let Some(n) = net.name {
            n.to_owned()
        } else {
            format!("Net-{code}")
        };
        writeln!(
            out,
            "    (net (code \"{code}\") (name {})",
            sexp_quote(&name)
        )
        .unwrap();
        for t in &net.terminals {
            let c = &comps[t.component];
            if matches!(
                c.kind,
                "ground" | "power" | "junction" | "port" | "testpoint"
            ) {
                continue;
            }
            writeln!(
                out,
                "      (node (ref {}) (pin {}) (pinfunction {}))",
                sexp_quote(c.id),
                sexp_quote(t.port),
                sexp_quote(t.port)
            )
            .unwrap();
        }
        writeln!(out, "    )").unwrap();
    }
    writeln!(out, "  )").unwrap();
    writeln!(out, ")").unwrap();
    out
}

fn sexp_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}
