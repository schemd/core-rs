use std::collections::{BTreeMap, BTreeSet, HashMap};

use schemd_core::{
    Compiler, ComponentKind, DiodeType, SchematicBuilder, SemanticColor, SourceType,
    TransformerCore, TransformerDots, TransistorType,
};

use crate::value::{UnitKind, parse_spice_value};
use crate::{
    Diagnostic, Error, ImportOptions, ImportOutput, canonical_spice_node, sanitize_schemd_ident,
};

#[derive(Debug)]
struct LogicalLine {
    line: usize,
    text: String,
}

#[derive(Debug, Clone)]
enum ParsedElement {
    Resistor {
        raw_name: String,
        n1: String,
        n2: String,
        value: String,
    },
    Capacitor {
        raw_name: String,
        n1: String,
        n2: String,
        value: String,
    },
    Inductor {
        raw_name: String,
        n1: String,
        n2: String,
        value: String,
    },
    Coupling {
        line: usize,
        raw_name: String,
        l1: String,
        l2: String,
        k: f64,
    },
    Diode {
        raw_name: String,
        anode: String,
        cathode: String,
        model: String,
    },
    Bjt {
        raw_name: String,
        collector: String,
        base: String,
        emitter: String,
        model: String,
    },
    Mosfet {
        raw_name: String,
        drain: String,
        gate: String,
        source: String,
        model: String,
    },
    Jfet {
        raw_name: String,
        drain: String,
        gate: String,
        source: String,
        model: String,
    },
    VoltageSource {
        raw_name: String,
        pos: String,
        neg: String,
        source_type: SourceType,
        label: String,
    },
    CurrentSource {
        raw_name: String,
        pos: String,
        neg: String,
        source_type: SourceType,
        label: String,
    },
    Vcvs {
        raw_name: String,
        pos: String,
        neg: String,
        cpos: String,
        cneg: String,
        gain: String,
    },
    Vccs {
        raw_name: String,
        pos: String,
        neg: String,
        cpos: String,
        cneg: String,
        gm: String,
    },
    SubcktCall {
        raw_name: String,
        nodes: Vec<String>,
        subckt: String,
    },
}

/// Import a structural SPICE netlist into a typed [`schemd_core::SchematicAst`]
/// and canonical `schemd` DSL source.
pub fn import_spice(source: &str, opts: &ImportOptions) -> Result<ImportOutput, Error> {
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    // Information the drawing cannot hold: warnings, or errors in strict mode.
    let mut losses: Vec<Diagnostic> = Vec::new();
    let mut cards = join_continuation_lines(source, &mut errors);
    let title_from_file = take_title(source, &mut cards, &mut warnings, &mut losses);

    // Pass 1: parse top-level cards, capturing `.model` types and `.subckt` port headers.
    let mut models: HashMap<String, String> = HashMap::new();
    let mut subckts: HashMap<String, Vec<String>> = HashMap::new();
    let mut elements: Vec<ParsedElement> = Vec::new();
    let mut title_override: Option<String> = None;
    let mut in_subckt_depth = 0usize;
    let params = collect_params(&cards, &mut warnings, &mut losses);

    for card in &cards {
        let trimmed = card.text.trim();
        if trimmed.is_empty() || trimmed.starts_with('*') {
            continue;
        }
        let tokens = if trimmed.starts_with('.') {
            tokenize_card(trimmed)
        } else {
            tokenize_card(&substitute_params(trimmed, &params))
        };
        if tokens.is_empty() {
            continue;
        }
        let head = tokens[0].as_str();
        if head.starts_with('.') {
            let dir = head.to_ascii_lowercase();
            match dir.as_str() {
                ".subckt" => {
                    in_subckt_depth += 1;
                    if in_subckt_depth == 1 && tokens.len() >= 3 {
                        let name = tokens[1].to_ascii_lowercase();
                        let ports: Vec<String> = tokens[2..]
                            .iter()
                            .take_while(|t| !starts_parameters(t))
                            .cloned()
                            .collect();
                        subckts.insert(name, ports);
                    }
                }
                ".ends" => {
                    in_subckt_depth = in_subckt_depth.saturating_sub(1);
                }
                ".model" => {
                    if in_subckt_depth == 0 && tokens.len() >= 3 {
                        let name = tokens[1].to_ascii_lowercase();
                        let ty = tokens[2]
                            .split('(')
                            .next()
                            .unwrap_or(&tokens[2])
                            .to_ascii_uppercase();
                        models.insert(name, ty);
                    }
                }
                ".title" => {
                    if in_subckt_depth == 0 {
                        if let Some(rest) = trimmed.get(head.len()..) {
                            let t = rest.trim();
                            if !t.is_empty() {
                                title_override = Some(t.to_owned());
                            }
                        }
                    }
                }
                ".end" => break,
                // Analysis, output and simulator settings say nothing about the circuit.
                ".op" | ".dc" | ".ac" | ".tran" | ".tf" | ".noise" | ".pz" | ".sens" | ".four"
                | ".options" | ".option" | ".print" | ".plot" | ".probe" | ".save" | ".meas"
                | ".measure" | ".step" | ".temp" | ".width" | ".backanno" | ".endc" => {}
                // `collect_params` has reported these.
                ".param" | ".params" => {}
                // The body of a subcircuit is not imported, so neither are its directives.
                _ if in_subckt_depth > 0 => {}
                _ => {
                    let lost = match dir.as_str() {
                        ".ic" => "; the initial conditions are lost",
                        ".nodeset" => "; the initial node voltages are lost",
                        ".include" | ".inc" | ".lib" => "; the file is not read",
                        ".global" => "; the global nodes are not joined to subcircuits",
                        _ => "",
                    };
                    losses.push(Diagnostic::warning(
                        "ignored-directive",
                        card.line,
                        format!("ignored SPICE directive '{trimmed}'{lost}"),
                    ));
                }
            }
            continue;
        }

        if in_subckt_depth > 0 {
            continue;
        }

        let Some(first) = head
            .as_bytes()
            .first()
            .map(|b| (*b as char).to_ascii_uppercase())
        else {
            continue;
        };

        match first {
            'R' => {
                if tokens.len() < 4 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("resistor '{head}' requires 2 nodes and a value"),
                    ));
                    continue;
                }
                report_value(head, &tokens[3], card.line, &mut losses);
                report_dropped(head, &tokens[4..], card.line, &mut losses);
                elements.push(ParsedElement::Resistor {
                    raw_name: head.to_owned(),
                    n1: tokens[1].clone(),
                    n2: tokens[2].clone(),
                    value: tokens[3].clone(),
                });
            }
            'C' => {
                if tokens.len() < 4 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("capacitor '{head}' requires 2 nodes and a value"),
                    ));
                    continue;
                }
                report_value(head, &tokens[3], card.line, &mut losses);
                report_dropped(head, &tokens[4..], card.line, &mut losses);
                elements.push(ParsedElement::Capacitor {
                    raw_name: head.to_owned(),
                    n1: tokens[1].clone(),
                    n2: tokens[2].clone(),
                    value: tokens[3].clone(),
                });
            }
            'L' => {
                if tokens.len() < 4 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("inductor '{head}' requires 2 nodes and a value"),
                    ));
                    continue;
                }
                report_value(head, &tokens[3], card.line, &mut losses);
                report_dropped(head, &tokens[4..], card.line, &mut losses);
                elements.push(ParsedElement::Inductor {
                    raw_name: head.to_owned(),
                    n1: tokens[1].clone(),
                    n2: tokens[2].clone(),
                    value: tokens[3].clone(),
                });
            }
            'K' => {
                if tokens.len() < 4 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("coupling card '{head}' requires 2 inductor names and coupling k"),
                    ));
                    continue;
                }
                report_value(head, &tokens[3], card.line, &mut losses);
                report_dropped(head, &tokens[4..], card.line, &mut losses);
                let k = spice_number(&tokens[3]).map_or(0.99, |v| v.si);
                elements.push(ParsedElement::Coupling {
                    line: card.line,
                    raw_name: head.to_owned(),
                    l1: tokens[1].to_ascii_lowercase(),
                    l2: tokens[2].to_ascii_lowercase(),
                    k,
                });
            }
            'D' => {
                if tokens.len() < 4 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("diode '{head}' requires anode, cathode, and model"),
                    ));
                    continue;
                }
                report_dropped(head, &tokens[4..], card.line, &mut losses);
                elements.push(ParsedElement::Diode {
                    raw_name: head.to_owned(),
                    anode: tokens[1].clone(),
                    cathode: tokens[2].clone(),
                    model: tokens[3].clone(),
                });
            }
            'Q' => {
                if tokens.len() < 5 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("BJT '{head}' requires collector, base, emitter, and model"),
                    ));
                    continue;
                }
                // After the model comes an area factor or `OFF`; another name there
                // means that the fourth node is a substrate.
                let has_substrate = tokens.len() >= 6
                    && !tokens[5].contains('=')
                    && !tokens[4].contains('=')
                    && !tokens[5].starts_with(['{', '\''])
                    && !tokens[5].eq_ignore_ascii_case("off")
                    && spice_number(&tokens[5]).is_none();
                let model_index = if has_substrate { 5 } else { 4 };
                report_dropped(head, &tokens[model_index + 1..], card.line, &mut losses);
                if has_substrate {
                    losses.push(Diagnostic::warning(
                        "ignored-substrate",
                        card.line,
                        format!(
                            "BJT '{head}' 4th substrate node '{}' omitted in 3-terminal schemd transistor",
                            tokens[4]
                        ),
                    ));
                }
                elements.push(ParsedElement::Bjt {
                    raw_name: head.to_owned(),
                    collector: tokens[1].clone(),
                    base: tokens[2].clone(),
                    emitter: tokens[3].clone(),
                    model: tokens[model_index].clone(),
                });
            }
            'M' => {
                if tokens.len() < 6 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("MOSFET '{head}' requires drain, gate, source, bulk, and model"),
                    ));
                    continue;
                }
                if canonical_spice_node(&tokens[4]) != canonical_spice_node(&tokens[3]) {
                    losses.push(Diagnostic::warning(
                        "ignored-bulk",
                        card.line,
                        format!(
                            "MOSFET '{head}' bulk node '{}' differs from source '{}'; schemd MOSFETs are 3-terminal",
                            tokens[4], tokens[3]
                        ),
                    ));
                }
                report_dropped(head, &tokens[6..], card.line, &mut losses);
                elements.push(ParsedElement::Mosfet {
                    raw_name: head.to_owned(),
                    drain: tokens[1].clone(),
                    gate: tokens[2].clone(),
                    source: tokens[3].clone(),
                    model: tokens[5].clone(),
                });
            }
            'J' => {
                if tokens.len() < 5 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("JFET '{head}' requires drain, gate, source, and model"),
                    ));
                    continue;
                }
                report_dropped(head, &tokens[5..], card.line, &mut losses);
                elements.push(ParsedElement::Jfet {
                    raw_name: head.to_owned(),
                    drain: tokens[1].clone(),
                    gate: tokens[2].clone(),
                    source: tokens[3].clone(),
                    model: tokens[4].clone(),
                });
            }
            'V' => {
                if tokens.len() < 3 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("voltage source '{head}' requires positive and negative nodes"),
                    ));
                    continue;
                }
                let (source_type, label) =
                    import_source(head, &tokens[3..], UnitKind::Volt, card.line, &mut losses);
                elements.push(ParsedElement::VoltageSource {
                    raw_name: head.to_owned(),
                    pos: tokens[1].clone(),
                    neg: tokens[2].clone(),
                    source_type,
                    label,
                });
            }
            'I' => {
                if tokens.len() < 3 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("current source '{head}' requires positive and negative nodes"),
                    ));
                    continue;
                }
                let (source_type, label) =
                    import_source(head, &tokens[3..], UnitKind::Amp, card.line, &mut losses);
                elements.push(ParsedElement::CurrentSource {
                    raw_name: head.to_owned(),
                    pos: tokens[1].clone(),
                    neg: tokens[2].clone(),
                    source_type,
                    label,
                });
            }
            'E' => {
                if report_behavioral(head, &tokens, card.line, &mut losses) {
                    continue;
                }
                if tokens.len() < 6 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("VCVS '{head}' requires 4 nodes and a gain"),
                    ));
                    continue;
                }
                report_value(head, &tokens[5], card.line, &mut losses);
                report_dropped(head, &tokens[6..], card.line, &mut losses);
                elements.push(ParsedElement::Vcvs {
                    raw_name: head.to_owned(),
                    pos: tokens[1].clone(),
                    neg: tokens[2].clone(),
                    cpos: tokens[3].clone(),
                    cneg: tokens[4].clone(),
                    gain: tokens[5].clone(),
                });
            }
            'G' => {
                if report_behavioral(head, &tokens, card.line, &mut losses) {
                    continue;
                }
                if tokens.len() < 6 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("VCCS '{head}' requires 4 nodes and transconductance"),
                    ));
                    continue;
                }
                report_value(head, &tokens[5], card.line, &mut losses);
                report_dropped(head, &tokens[6..], card.line, &mut losses);
                elements.push(ParsedElement::Vccs {
                    raw_name: head.to_owned(),
                    pos: tokens[1].clone(),
                    neg: tokens[2].clone(),
                    cpos: tokens[3].clone(),
                    cneg: tokens[4].clone(),
                    gm: tokens[5].clone(),
                });
            }
            'X' => {
                // Xname n1 n2 ... subckt [params...]
                let positional: Vec<&String> = tokens[1..]
                    .iter()
                    .take_while(|t| !starts_parameters(t))
                    .collect();
                if positional.len() < 2 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("subcircuit instance '{head}' requires at least one node and subcircuit name"),
                    ));
                    continue;
                }
                report_dropped(
                    head,
                    &tokens[1 + positional.len()..],
                    card.line,
                    &mut losses,
                );
                let subckt = positional.last().unwrap().to_string();
                let nodes = positional[..positional.len() - 1]
                    .iter()
                    .map(|s| (*s).clone())
                    .collect();
                elements.push(ParsedElement::SubcktCall {
                    raw_name: head.to_owned(),
                    nodes,
                    subckt,
                });
            }
            _ => {
                losses.push(Diagnostic::warning("unsupported-element",
                        card.line,
                        format!("unsupported SPICE element '{head}'"),
                    )
                    .with_hint("only structural primitives (R, C, L, K, D, Q, M, J, V, I, E, G, X) are imported"),
                );
            }
        }
    }

    if errors.is_empty() && elements.is_empty() {
        errors.push(Diagnostic::error(
            "empty-netlist",
            0,
            "SPICE input contains no importable circuit elements",
        ));
    }
    if !errors.is_empty() {
        return Err(import_errors(opts.strict, errors, losses));
    }

    // Pass 2: Pair coupled inductors (K cards) into two-winding transformers.
    let mut inductor_by_name: HashMap<String, usize> = HashMap::new();
    for (idx, el) in elements.iter().enumerate() {
        if let ParsedElement::Inductor { raw_name, .. } = el {
            inductor_by_name.insert(raw_name.to_ascii_lowercase(), idx);
        }
    }
    let mut consumed_inductors: BTreeSet<usize> = BTreeSet::new();
    let mut transformers: Vec<(String, usize, usize, f64, String)> = Vec::new();
    for el in &elements {
        if let ParsedElement::Coupling {
            line,
            raw_name,
            l1,
            l2,
            k,
        } = el
        {
            match (inductor_by_name.get(l1), inductor_by_name.get(l2)) {
                (Some(&i1), Some(&i2))
                    if i1 != i2
                        && !consumed_inductors.contains(&i1)
                        && !consumed_inductors.contains(&i2) =>
                {
                    consumed_inductors.insert(i1);
                    consumed_inductors.insert(i2);
                    let label = match (&elements[i1], &elements[i2]) {
                        (
                            ParsedElement::Inductor { value: v1, .. },
                            ParsedElement::Inductor { value: v2, .. },
                        ) => transformer_label(raw_name, v1, v2, *k, *line, &mut losses),
                        _ => continue,
                    };
                    transformers.push((raw_name.clone(), i1, i2, *k, label));
                }
                _ => {
                    losses.push(Diagnostic::warning("unresolved-coupling",
                            *line,
                            format!(
                                "coupling card '{raw_name}' references unknown or already-coupled inductors '{l1}', '{l2}'"
                            ),
                        ),
                    );
                }
            }
        }
    }

    if opts.strict && !losses.is_empty() {
        return Err(import_errors(opts.strict, errors, losses));
    }
    warnings.append(&mut losses);
    warnings.sort_by_key(|d| d.line);

    // Pass 3: Build SchematicBuilder + node-to-terminals map.
    let title = opts
        .title
        .clone()
        .or(title_override)
        .or(title_from_file)
        .unwrap_or_else(|| "Imported SPICE circuit".to_owned());

    let mut builder = SchematicBuilder::new().title(title).auto_bounds();
    let mut used_ids: BTreeSet<String> = BTreeSet::new();
    let mut net_terminals: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut register_node = |raw_node: &str, comp_id: &str, port: &str| {
        let key = canonical_spice_node(raw_node);
        net_terminals
            .entry(key)
            .or_default()
            .push((comp_id.to_owned(), port.to_owned()));
    };

    // Emit merged transformers first (preserving deterministic order).
    for (raw_name, i1, i2, k, label) in &transformers {
        let (
            ParsedElement::Inductor { n1: p1, n2: p2, .. },
            ParsedElement::Inductor { n1: s1, n2: s2, .. },
        ) = (&elements[*i1], &elements[*i2])
        else {
            continue;
        };
        let id = unique_id(raw_name, "T", &mut used_ids);
        let core = if k.abs() >= 0.9 {
            TransformerCore::Iron
        } else {
            TransformerCore::Air
        };
        let dots = if *k < 0.0 {
            TransformerDots::Opposite
        } else {
            TransformerDots::Same
        };
        builder = builder.transformer(&id, |c| {
            c.label(label.clone())
                .color(SemanticColor::Purple)
                .option("core", core.as_str())
                .option("dots", dots.as_str())
        });
        register_node(p1, &id, "primary-in");
        register_node(p2, &id, "primary-out");
        register_node(s1, &id, "secondary-in");
        register_node(s2, &id, "secondary-out");
    }

    for (idx, el) in elements.iter().enumerate() {
        if consumed_inductors.contains(&idx) {
            continue;
        }
        match el {
            ParsedElement::Coupling { .. } => {}
            ParsedElement::Resistor {
                raw_name,
                n1,
                n2,
                value,
                ..
            } => {
                let id = unique_id(raw_name, "R", &mut used_ids);
                let label = format_imported_value(value, UnitKind::Ohm);
                builder = builder.resistor(&id, |c| c.label(label).color(SemanticColor::Amber));
                register_node(n1, &id, "in");
                register_node(n2, &id, "out");
            }
            ParsedElement::Capacitor {
                raw_name,
                n1,
                n2,
                value,
                ..
            } => {
                let id = unique_id(raw_name, "C", &mut used_ids);
                let label = format_imported_value(value, UnitKind::Farad);
                builder = builder.capacitor(&id, |c| c.label(label).color(SemanticColor::Cyan));
                register_node(n1, &id, "in");
                register_node(n2, &id, "out");
            }
            ParsedElement::Inductor {
                raw_name,
                n1,
                n2,
                value,
                ..
            } => {
                let id = unique_id(raw_name, "L", &mut used_ids);
                let label = format_imported_value(value, UnitKind::Henry);
                builder = builder.inductor(&id, |c| c.label(label).color(SemanticColor::Purple));
                register_node(n1, &id, "in");
                register_node(n2, &id, "out");
            }
            ParsedElement::Diode {
                raw_name,
                anode,
                cathode,
                model,
                ..
            } => {
                let id = unique_id(raw_name, "D", &mut used_ids);
                let m = model.to_ascii_lowercase();
                let dtype = if m.contains("zener") || m.contains("bzx") || m.contains("1n47") {
                    DiodeType::Zener
                } else if m.contains("schottky") || m.contains("1n58") || m.contains("bat") {
                    DiodeType::Schottky
                } else if m.contains("led") {
                    DiodeType::Led
                } else {
                    DiodeType::Standard
                };
                builder = builder.diode(&id, |c| {
                    c.label(model.clone())
                        .color(SemanticColor::Blue)
                        .diode_type(dtype)
                });
                register_node(anode, &id, "anode");
                register_node(cathode, &id, "cathode");
            }
            ParsedElement::Bjt {
                raw_name,
                collector,
                base,
                emitter,
                model,
                ..
            } => {
                let id = unique_id(raw_name, "Q", &mut used_ids);
                let m_lower = model.to_ascii_lowercase();
                let is_pnp = models.get(&m_lower).is_some_and(|t| t == "PNP")
                    || m_lower.contains("pnp")
                    || m_lower.contains("2n3906")
                    || m_lower.contains("bc557");
                let tty = if is_pnp {
                    TransistorType::Pnp
                } else {
                    TransistorType::Npn
                };
                builder = builder.transistor(&id, |c| {
                    c.label(model.clone())
                        .color(SemanticColor::Emerald)
                        .transistor_type(tty)
                });
                register_node(collector, &id, "collector");
                register_node(base, &id, "base");
                register_node(emitter, &id, "emitter");
            }
            ParsedElement::Mosfet {
                raw_name,
                drain,
                gate,
                source,
                model,
                ..
            } => {
                let id = unique_id(raw_name, "M", &mut used_ids);
                let m_lower = model.to_ascii_lowercase();
                let is_pmos =
                    models.get(&m_lower).is_some_and(|t| t == "PMOS") || m_lower.contains("pmos");
                let tty = if is_pmos {
                    TransistorType::Pmos
                } else {
                    TransistorType::Nmos
                };
                builder = builder.transistor(&id, |c| {
                    c.label(model.clone())
                        .color(SemanticColor::Emerald)
                        .transistor_type(tty)
                });
                register_node(drain, &id, "drain");
                register_node(gate, &id, "gate");
                register_node(source, &id, "source");
            }
            ParsedElement::Jfet {
                raw_name,
                drain,
                gate,
                source,
                model,
                ..
            } => {
                let id = unique_id(raw_name, "J", &mut used_ids);
                let m_lower = model.to_ascii_lowercase();
                let is_pjfet =
                    models.get(&m_lower).is_some_and(|t| t == "PJF") || m_lower.contains("pjf");
                let tty = if is_pjfet {
                    TransistorType::Pjfet
                } else {
                    TransistorType::Njfet
                };
                builder = builder.transistor(&id, |c| {
                    c.label(model.clone())
                        .color(SemanticColor::Emerald)
                        .transistor_type(tty)
                });
                register_node(drain, &id, "drain");
                register_node(gate, &id, "gate");
                register_node(source, &id, "source");
            }
            ParsedElement::VoltageSource {
                raw_name,
                pos,
                neg,
                source_type,
                label,
            } => {
                let id = unique_id(raw_name, "V", &mut used_ids);
                builder = builder.source(&id, |c| {
                    let c = c.color(SemanticColor::Blue).source_type(*source_type);
                    if label.is_empty() {
                        c
                    } else {
                        c.label(label.clone())
                    }
                });
                register_node(pos, &id, "positive");
                register_node(neg, &id, "negative");
            }
            ParsedElement::CurrentSource {
                raw_name,
                pos,
                neg,
                source_type,
                label,
            } => {
                let id = unique_id(raw_name, "I", &mut used_ids);
                builder = builder.source(&id, |c| {
                    let c = c.color(SemanticColor::Blue).source_type(*source_type);
                    if label.is_empty() {
                        c
                    } else {
                        c.label(label.clone())
                    }
                });
                register_node(pos, &id, "positive");
                register_node(neg, &id, "negative");
            }
            ParsedElement::Vcvs {
                raw_name,
                pos,
                neg,
                cpos,
                cneg,
                gain,
                ..
            } => {
                let id = unique_id(raw_name, "E", &mut used_ids);
                builder = builder.source(&id, |c| {
                    c.label(format_gain(gain))
                        .color(SemanticColor::Blue)
                        .source_type(SourceType::Vcvs)
                });
                register_node(pos, &id, "positive");
                register_node(neg, &id, "negative");
                register_node(cpos, &id, "control-positive");
                register_node(cneg, &id, "control-negative");
            }
            ParsedElement::Vccs {
                raw_name,
                pos,
                neg,
                cpos,
                cneg,
                gm,
                ..
            } => {
                let id = unique_id(raw_name, "G", &mut used_ids);
                builder = builder.source(&id, |c| {
                    c.label(format_gain(gm))
                        .color(SemanticColor::Blue)
                        .source_type(SourceType::Vccs)
                });
                register_node(pos, &id, "positive");
                register_node(neg, &id, "negative");
                register_node(cpos, &id, "control-positive");
                register_node(cneg, &id, "control-negative");
            }
            ParsedElement::SubcktCall {
                raw_name,
                nodes,
                subckt,
                ..
            } => {
                let id = unique_id(raw_name, "U", &mut used_ids);
                let sub_lower = subckt.to_ascii_lowercase();
                // Recognize standard 3-pin op-amp subcircuit calls directly!
                if nodes.len() == 3 && (sub_lower.contains("opamp") || sub_lower == "schemd_opamp")
                {
                    builder = builder.component(ComponentKind::Amplifier, &id, |c| {
                        c.label(subckt.clone()).color(SemanticColor::Blue)
                    });
                    register_node(&nodes[0], &id, "positive");
                    register_node(&nodes[1], &id, "negative");
                    register_node(&nodes[2], &id, "out");
                } else {
                    let raw_pins: Vec<String> = subckts
                        .get(&sub_lower)
                        .filter(|p| p.len() == nodes.len())
                        .cloned()
                        .unwrap_or_else(|| (1..=nodes.len()).map(|i| format!("P{i}")).collect());
                    let mut used_pins = BTreeSet::new();
                    let pins: Vec<String> = raw_pins
                        .iter()
                        .enumerate()
                        .map(|(i, p)| sanitize_ic_pin(p, i + 1, &mut used_pins))
                        .collect();
                    let split = pins.len().div_ceil(2);
                    let left = pins[..split].join(",");
                    let right = pins[split..].join(",");
                    builder = builder.ic(&id, |mut c| {
                        c = c.label(subckt.clone()).color(SemanticColor::Blue);
                        if !left.is_empty() {
                            c = c.option("left", left);
                        }
                        if !right.is_empty() {
                            c = c.option("right", right);
                        }
                        c
                    });
                    for (node, pin) in nodes.iter().zip(pins.iter()) {
                        register_node(node, &id, pin);
                    }
                }
            }
        }
    }

    // Add a single ground component if SPICE node "0" is referenced.
    if let Some(gnd_terms) = net_terminals.get_mut("0") {
        let gnd_id = unique_id("GND", "G", &mut used_ids);
        builder = builder.ground(&gnd_id, |c| c.color(SemanticColor::Slate));
        gnd_terms.insert(0, (gnd_id, "in".to_owned()));
    }

    // Emit orthogonal wires connecting every multi-terminal net.
    let mut used_net_names: BTreeSet<String> = BTreeSet::new();
    for (node_name, terms) in &net_terminals {
        if terms.len() < 2 {
            continue;
        }
        let wire_net_attr = if node_name == "0" {
            None
        } else if node_name.chars().any(|c| c.is_ascii_alphabetic()) {
            let candidate = sanitize_schemd_ident(node_name, "n_");
            if used_net_names.insert(candidate.clone()) {
                Some(candidate)
            } else {
                None
            }
        } else {
            None
        };
        let wire_color = if node_name == "0" {
            SemanticColor::Slate
        } else {
            SemanticColor::Amber
        };
        for pair in terms.windows(2) {
            let (a_id, a_port) = &pair[0];
            let (b_id, b_port) = &pair[1];
            if a_id == b_id && a_port == b_port {
                continue;
            }
            let net_label = wire_net_attr.clone();
            builder = builder.wire(
                (a_id.as_str(), a_port.as_str()),
                (b_id.as_str(), b_port.as_str()),
                |mut w| {
                    w = w.ortho().color(wire_color);
                    if let Some(n) = net_label {
                        w = w.net(n);
                    }
                    w
                },
            );
        }
    }

    let ast = builder.build_ast();
    let dsl = ast.to_dsl();

    let mut verified = false;
    if opts.verify_topology {
        let mut compiler = Compiler::default();
        let doc = compiler.compile(&dsl)?;

        let expected = canonical_groups_from_spice(&net_terminals);
        let actual = canonical_groups_from_doc(&doc);
        if expected != actual {
            return Err(Error::Diagnostics(vec![Diagnostic::error(
                "topology-mismatch",
                0,
                format!(
                    "imported schemd netlist does not match SPICE connectivity (expected {} nets, got {})",
                    expected.len(),
                    actual.len()
                ),
            )]));
        }
        verified = true;
    }

    Ok(ImportOutput {
        dsl,
        ast,
        warnings,
        verified,
    })
}

/// Combine fatal errors with, in strict mode, every reported loss.
fn import_errors(strict: bool, mut errors: Vec<Diagnostic>, losses: Vec<Diagnostic>) -> Error {
    if strict {
        errors.extend(losses.into_iter().map(|loss| Diagnostic {
            severity: crate::Severity::Error,
            ..loss
        }));
    }
    errors.sort_by_key(|d| d.line);
    Error::Diagnostics(errors)
}

fn canonical_groups_from_spice(
    net_terminals: &BTreeMap<String, Vec<(String, String)>>,
) -> BTreeSet<Vec<(String, String)>> {
    let mut groups = BTreeSet::new();
    for terms in net_terminals.values() {
        let mut unique: Vec<(String, String)> = terms.clone();
        unique.sort();
        unique.dedup();
        if unique.len() >= 2 {
            groups.insert(unique);
        }
    }
    groups
}

fn canonical_groups_from_doc(doc: &schemd_core::Document<'_>) -> BTreeSet<Vec<(String, String)>> {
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

fn format_imported_value(raw: &str, unit: UnitKind) -> String {
    if let Some(val) = spice_number(raw) {
        val.to_schemd_label(unit)
    } else {
        raw.to_owned()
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

/// Read a plain SPICE number: digits followed only by letters (scale suffix and
/// unit). [`parse_spice_value`] alone also takes the leading digits of an
/// expression, so `2*RV` would read as 2.
fn spice_number(raw: &str) -> Option<crate::value::EngineeringValue> {
    let text = raw
        .trim()
        .replace(['\u{b5}', '\u{3bc}'], "u")
        .replace(['\u{3a9}', '\u{2126}'], "");
    text.trim_end_matches(|c: char| c.is_ascii_alphabetic())
        .parse::<f64>()
        .ok()?;
    parse_spice_value(&text)
}

/// Label for the gain of a controlled source. The SPICE text stays unless a
/// `schemd` label reads it as another number (`10M` is milli in SPICE only).
fn format_gain(raw: &str) -> String {
    match spice_number(raw) {
        Some(val) if crate::value::parse_schemd_value(raw) != Some(val) => {
            val.to_schemd_label(UnitKind::Dimensionless)
        }
        _ => raw.to_owned(),
    }
}

/// Whether a token of an `X` or `.subckt` card starts its parameter list.
fn starts_parameters(token: &str) -> bool {
    token.contains('=') || token.eq_ignore_ascii_case("params:")
}

/// Collect the top-level `.param` definitions, by lowercase name, before any
/// card is read, because a deck may use a parameter above its definition. Only
/// plain numbers are resolved; `None` marks a parameter with two values.
fn collect_params(
    cards: &[LogicalLine],
    warnings: &mut Vec<Diagnostic>,
    losses: &mut Vec<Diagnostic>,
) -> HashMap<String, Option<String>> {
    let mut params: HashMap<String, Option<String>> = HashMap::new();
    let mut inlined: Vec<(String, usize, String)> = Vec::new();
    let mut depth = 0usize;
    for card in cards {
        let tokens = tokenize_card(&card.text);
        let Some(head) = tokens.first() else {
            continue;
        };
        match head.to_ascii_lowercase().as_str() {
            ".end" => break,
            ".subckt" => depth += 1,
            ".ends" => depth = depth.saturating_sub(1),
            ".param" | ".params" if depth == 0 => {
                for token in &tokens[1..] {
                    let (name, raw) = token.split_once('=').unwrap_or((token, ""));
                    let value = raw.trim_matches(['{', '}', '\'']).trim();
                    let key = name.trim().to_ascii_lowercase();
                    let problem = if key.is_empty() {
                        "has no parameter name"
                    } else if spice_number(value).is_none() {
                        params.insert(key, None);
                        "is not a plain number"
                    } else if params
                        .get(&key)
                        .is_some_and(|old| old.as_deref() != Some(value))
                    {
                        params.insert(key, None);
                        "gives the parameter a second value"
                    } else {
                        if !params.contains_key(&key) {
                            params.insert(key.clone(), Some(value.to_owned()));
                            inlined.push((key, card.line, token.clone()));
                        }
                        continue;
                    };
                    losses.push(
                        Diagnostic::warning(
                            "unresolved-parameter",
                            card.line,
                            format!("parameter '{token}' {problem} and is not resolved"),
                        )
                        .with_hint("define each parameter once, as a number such as RV=1k"),
                    );
                }
            }
            _ => {}
        }
    }
    for (key, line, token) in inlined {
        if params.get(&key).is_some_and(Option::is_some) {
            warnings.push(Diagnostic::warning(
                "inlined-parameter",
                line,
                format!(
                    "parameter '{token}' is written into the values that use it; its name is not kept"
                ),
            ));
        }
    }
    params
}

/// Replace `{NAME}` and `'NAME'` by the value of a resolved parameter, and
/// `{1k}` by the number in it. Other expressions stay as they are.
fn substitute_params(text: &str, params: &HashMap<String, Option<String>>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(['{', '\'']) {
        let close = if rest[start..].starts_with('{') {
            '}'
        } else {
            '\''
        };
        let Some(len) = rest[start + 1..].find(close) else {
            break;
        };
        let end = start + len + 2;
        let inner = rest[start + 1..end - 1].trim();
        out.push_str(&rest[..start]);
        match params.get(&inner.to_ascii_lowercase()) {
            Some(Some(value)) => out.push_str(value),
            _ if spice_number(inner).is_some() => out.push_str(inner),
            _ => out.push_str(&rest[start..end]),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Report a value that is not a number, such as an unresolved parameter.
fn report_value(head: &str, value: &str, line: usize, losses: &mut Vec<Diagnostic>) {
    if spice_number(value).is_none() {
        losses.push(
            Diagnostic::warning(
                "unresolved-value",
                line,
                format!("value '{value}' of '{head}' is not a number"),
            )
            .with_hint("write a number, or define the parameter with a numeric .param"),
        );
    }
}

/// Report the rest of a card, which has no place in the drawing.
fn report_dropped(head: &str, rest: &[String], line: usize, losses: &mut Vec<Diagnostic>) {
    if rest.is_empty() {
        return;
    }
    let initial = rest
        .iter()
        .any(|t| t.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("ic=")));
    losses.push(Diagnostic::warning(
        "dropped-parameter",
        line,
        format!(
            "'{}' of '{head}' is not imported{}",
            rest.join(" "),
            if initial {
                "; the initial condition is lost"
            } else {
                ""
            }
        ),
    ));
}

/// Report an `E` or `G` card whose nodes are an expression (`POLY(1)`,
/// `VALUE={...}`, `TABLE {...}`). Such a card has no equivalent and is skipped.
fn report_behavioral(
    head: &str,
    tokens: &[String],
    line: usize,
    losses: &mut Vec<Diagnostic>,
) -> bool {
    let probe = &tokens[1..tokens.len().min(5)];
    let behavioral = probe.iter().any(|n| n.contains(['(', '{', '=']))
        || (tokens.len() >= 7 && tokens[3].eq_ignore_ascii_case("poly"));
    if behavioral {
        losses.push(
            Diagnostic::warning(
                "unsupported-element",
                line,
                format!("controlled source '{head}' uses an expression and is skipped"),
            )
            .with_hint("only linear sources with two control nodes and a gain are imported"),
        );
    }
    behavioral
}

/// Choose the type and label for the value part of a `V` or `I` card. A label
/// holds one magnitude or, for the shapes without one, the waveform text.
fn import_source(
    head: &str,
    spec: &[String],
    unit: UnitKind,
    line: usize,
    losses: &mut Vec<Diagnostic>,
) -> (SourceType, String) {
    let (dc, ac, pulse) = if unit == UnitKind::Volt {
        (
            SourceType::VoltageDc,
            SourceType::VoltageAc,
            SourceType::VoltagePulse,
        )
    } else {
        // There is no pulsed current source.
        (
            SourceType::CurrentDc,
            SourceType::CurrentAc,
            SourceType::CurrentDc,
        )
    };
    let Some(first) = spec.first() else {
        return (dc, String::new());
    };
    let (name, inner) = first.split_once('(').unwrap_or((first, ""));
    let name = name.to_ascii_uppercase();
    let magnitude = |value: &str, rest: &[String], losses: &mut Vec<Diagnostic>| {
        report_value(head, value, line, losses);
        report_dropped(head, rest, line, losses);
        format_imported_value(value, unit)
    };
    match name.as_str() {
        "SIN" | "SINE" => {
            // `SIN(0 1 1k)`, `SIN (0 1 1k)` or `SIN 0 1 1k`.
            let (args, used) = match spec.get(1) {
                _ if !inner.is_empty() => (inner.to_owned(), 1),
                Some(next) if next.starts_with('(') => (next.clone(), 2),
                _ => (spec[1..].join(" "), spec.len()),
            };
            let amplitude = args
                .split(|c: char| c.is_whitespace() || matches!(c, ',' | '(' | ')'))
                .filter(|t| !t.is_empty())
                .nth(1)
                .and_then(spice_number);
            let Some(amplitude) = amplitude else {
                let text = spec.join(" ");
                report_value(head, &text, line, losses);
                return (ac, text);
            };
            let label = amplitude.to_schemd_label(unit);
            losses.push(Diagnostic::warning(
                "lossy-waveform",
                line,
                format!(
                    "'{}' of '{head}' is imported as its amplitude '{label}'; its offset, frequency and other settings are lost",
                    spec[..used].join(" ")
                ),
            ));
            report_dropped(head, &spec[used..], line, losses);
            (ac, label)
        }
        "PULSE" | "PWL" | "EXP" | "SFFM" => {
            let text = spec.join(" ");
            if text.contains(['{', '\'']) {
                report_value(head, &text, line, losses);
            }
            (if name == "PULSE" { pulse } else { dc }, text)
        }
        "AC" if inner.is_empty() => {
            // The magnitude is 1 when the card leaves it out.
            let value = spec.get(1).map_or("1", String::as_str);
            (ac, magnitude(value, spec.get(2..).unwrap_or(&[]), losses))
        }
        "DC" if inner.is_empty() && spec.len() > 1 => (dc, magnitude(&spec[1], &spec[2..], losses)),
        _ => (dc, magnitude(first, &spec[1..], losses)),
    }
}

/// Turns ratio of two coupled inductors. The exporter writes a ratio with a 1 mH
/// primary and a fixed coupling, so any other inductance or coupling is a loss.
fn transformer_label(
    head: &str,
    primary: &str,
    secondary: &str,
    coupling: f64,
    line: usize,
    losses: &mut Vec<Diagnostic>,
) -> String {
    let (Some(lp), Some(ls)) = (spice_number(primary), spice_number(secondary)) else {
        return "1:1".to_owned();
    };
    let ratio = (lp.si / ls.si).sqrt();
    let (n1, n2) = if !(lp.si > 0.0 && ls.si > 0.0) || (ratio - 1.0).abs() < 1e-3 {
        (1.0, 1.0)
    } else if ratio >= 1.0 {
        ((ratio * 100.0).round() / 100.0, 1.0)
    } else {
        (1.0, (100.0 / ratio).round() / 100.0)
    };
    let label = format!("{n1}:{n2}");
    let close = |a: f64, b: f64| (a - b).abs() <= 0.01 * b.abs();
    let written_coupling = if coupling.abs() >= 0.9 { 0.99 } else { 0.85 };
    if !close(lp.si, 1e-3)
        || !close(ls.si, 1e-3 * (n2 / n1) * (n2 / n1))
        || !close(coupling.abs(), written_coupling)
    {
        losses.push(Diagnostic::warning(
            "lossy-transformer",
            line,
            format!(
                "transformer '{head}' is imported as the turns ratio {label}; the inductances {primary} and {secondary} and the coupling {coupling} are lost"
            ),
        ));
    }
    label
}

/// Join SPICE `+` continuation lines, strip inline `;` and `$` comments, and
/// leave out `.control` blocks, whose lines are simulator commands and not cards.
fn join_continuation_lines(source: &str, errors: &mut Vec<Diagnostic>) -> Vec<LogicalLine> {
    let mut cards: Vec<LogicalLine> = Vec::new();
    let mut control_start: Option<usize> = None;

    for (zero_idx, raw) in source.lines().enumerate() {
        let line_no = zero_idx + 1;
        let stripped = strip_inline_comment(raw).trim();
        if stripped.is_empty() {
            continue;
        }
        let head = stripped.split_whitespace().next().unwrap_or_default();
        if control_start.is_some() {
            if head.eq_ignore_ascii_case(".endc") {
                control_start = None;
            } else if head.eq_ignore_ascii_case(".end") {
                break;
            }
            continue;
        }
        if head.eq_ignore_ascii_case(".control") {
            control_start = Some(line_no);
            continue;
        }
        if let Some(cont) = stripped.strip_prefix('+') {
            if let Some(last) = cards.last_mut() {
                last.text.push(' ');
                last.text.push_str(cont.trim());
                continue;
            }
        }
        cards.push(LogicalLine {
            line: line_no,
            text: stripped.to_owned(),
        });
        if head.eq_ignore_ascii_case(".end") {
            break;
        }
    }
    if let Some(line) = control_start {
        errors.push(
            Diagnostic::error(
                "unterminated-control",
                line,
                "the .control block has no .endc, so the parts after it cannot be read",
            )
            .with_hint("end the block with .endc"),
        );
    }
    cards
}

/// Take the title from line 1 and remove that line from the cards.
///
/// SPICE reads line 1 as the title whatever it says. Fragments without a title
/// are common, so a line that is a complete card and connects to the rest of the
/// deck is read as a part. That differs from a simulator, so it is reported.
fn take_title(
    source: &str,
    cards: &mut Vec<LogicalLine>,
    warnings: &mut Vec<Diagnostic>,
    losses: &mut Vec<Diagnostic>,
) -> Option<String> {
    let line = source.lines().next()?.trim();
    if let Some(comment) = line.strip_prefix('*') {
        let title = comment.trim();
        return (!title.is_empty()).then(|| title.to_owned());
    }
    if line.is_empty() || line.starts_with('.') {
        return None;
    }
    if cards.first().is_some_and(|card| card.line == 1) {
        if is_connected_card(&cards[0].text, &cards[1..]) {
            losses.push(
                Diagnostic::warning(
                    "missing-title",
                    1,
                    format!("line 1 '{line}' is read as a part, but SPICE reads it as the title"),
                )
                .with_hint("put a title or a line with only '*' above it"),
            );
            return None;
        }
        let removed = cards.remove(0);
        let tokens = tokenize_card(&removed.text);
        if card_nodes(&tokens).is_some() && is_numbered_reference(&tokens[0]) {
            warnings.push(
                Diagnostic::warning(
                    "title-like-part",
                    1,
                    format!("line 1 '{line}' is read as the title and not as a part"),
                )
                .with_hint("if it is a part, put a title or a line with only '*' above it"),
            );
        }
    }
    Some(line.to_owned())
}

/// Whether `text` is a complete element card with nodes that `others` use too.
/// In `Low pass filter 10k`, which has the form of an inductor card, `pass` and
/// `filter` are nodes of no other card.
fn is_connected_card(text: &str, others: &[LogicalLine]) -> bool {
    let tokens = tokenize_card(text);
    let Some(nodes) = card_nodes(&tokens) else {
        return false;
    };
    let is_model = |name: &str| {
        others.iter().any(|card| {
            let t = tokenize_card(&card.text);
            t.len() >= 2 && t[0].eq_ignore_ascii_case(".model") && t[1].eq_ignore_ascii_case(name)
        })
    };
    let is_value = |token: &str| {
        token.starts_with(|c: char| c.is_ascii_digit() || "+-.{'".contains(c))
            || token.contains('=')
            || is_model(token)
    };
    let rest = tokens.get(1 + nodes.len()..).unwrap_or(&[]);
    let kind = element_letter(&tokens[0]);
    let complete = match (kind, rest.first()) {
        ('V' | 'I', None) => true,
        ('V' | 'I', Some(spec)) => {
            let shape = spec.split('(').next().unwrap_or(spec).to_ascii_uppercase();
            is_value(spec)
                || matches!(
                    shape.as_str(),
                    "DC" | "AC" | "SIN" | "SINE" | "PULSE" | "PWL" | "EXP" | "SFFM"
                )
        }
        ('R' | 'C' | 'L' | 'K' | 'E' | 'G', Some(value)) => is_value(value),
        ('D' | 'Q' | 'M' | 'J' | 'X', Some(_)) => true,
        _ => false,
    };
    if !complete {
        return false;
    }

    let mut used: BTreeSet<String> = BTreeSet::from(["0".to_owned()]);
    let mut has_parts = false;
    let mut subckt_depth = 0usize;
    for card in others {
        let t = tokenize_card(&card.text);
        let Some(first) = t.first() else {
            continue;
        };
        if first.eq_ignore_ascii_case(".subckt") {
            subckt_depth += 1;
            continue;
        }
        if first.eq_ignore_ascii_case(".ends") {
            subckt_depth = subckt_depth.saturating_sub(1);
            continue;
        }
        if first.eq_ignore_ascii_case(".end") {
            break;
        }
        if subckt_depth > 0 {
            continue;
        }
        if let Some(other) = card_nodes(&t) {
            has_parts = true;
            // A `K` card names inductors where other cards name nodes.
            if element_letter(&t[0]) == 'L' && kind == 'K' {
                used.insert(canonical_spice_node(&t[0]));
            } else {
                used.extend(other.iter().map(|n| canonical_spice_node(n)));
            }
        }
    }
    let shared = nodes
        .iter()
        .filter(|n| used.contains(&canonical_spice_node(n)))
        .count();
    shared == nodes.len() || (is_numbered_reference(&tokens[0]) && (shared > 0 || !has_parts))
}

/// The node tokens of an element card, or `None` when the card is too short or
/// is not an element that import reads.
fn card_nodes(tokens: &[String]) -> Option<&[String]> {
    let name = tokens.first()?;
    if name.len() < 2 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let count = match element_letter(name) {
        'R' | 'C' | 'L' | 'K' | 'D' | 'V' | 'I' => 2,
        'Q' | 'J' => 3,
        'M' | 'E' | 'G' => 4,
        // The last name before the parameters is the subcircuit.
        'X' => tokens[1..]
            .iter()
            .take_while(|t| !starts_parameters(t))
            .count()
            .checked_sub(1)
            .filter(|&n| n > 0)?,
        _ => return None,
    };
    tokens.get(1..=count)
}

fn element_letter(name: &str) -> char {
    name.chars().next().map_or(' ', |c| c.to_ascii_uppercase())
}

/// One letter and a number, such as `R1`. Words of a title rarely have this form.
fn is_numbered_reference(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && !chars.as_str().is_empty()
        && chars.all(|c| c.is_ascii_digit())
}

fn strip_inline_comment(line: &str) -> &str {
    if line.trim_start().starts_with('*') {
        return "";
    }
    // Strip ';' and ' $ ' inline comments outside quotes.
    let mut quote: Option<char> = None;
    for (idx, ch) in line.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            ';' => return &line[..idx],
            // `$` can also be part of a name, so a comment needs a space on both sides.
            '$' if line[..idx].ends_with(char::is_whitespace)
                && line[idx + 1..]
                    .chars()
                    .next()
                    .is_none_or(char::is_whitespace) =>
            {
                return &line[..idx];
            }
            _ => {}
        }
    }
    line
}

/// Tokenize a SPICE card, keeping expressions like `PULSE(0 5 0 1n 1n 5u 10u)` or
/// `{2 * RV}` and assignments like `IC = 2` intact as a single token.
fn tokenize_card(card: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut paren_depth = 0usize;
    let mut quote: Option<char> = None;

    for ch in card.chars() {
        if let Some(q) = quote {
            cur.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                cur.push(ch);
            }
            '(' | '{' => {
                paren_depth += 1;
                cur.push(ch);
            }
            ')' | '}' => {
                paren_depth = paren_depth.saturating_sub(1);
                cur.push(ch);
            }
            c if (c.is_whitespace() || c == ',') && paren_depth == 0 => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    let mut joined: Vec<String> = Vec::with_capacity(tokens.len());
    for token in tokens {
        let can_join = joined.len() > 1;
        match joined.last_mut() {
            Some(last) if can_join && (token.starts_with('=') || last.ends_with('=')) => {
                last.push_str(&token);
            }
            _ => joined.push(token),
        }
    }
    joined
}
