use std::collections::{BTreeMap, BTreeSet, HashMap};

use schemd_core::{
    Compiler, ComponentKind, DiodeType, SchematicBuilder, SemanticColor, SourceType,
    TransformerCore, TransformerDots, TransistorType,
};

use crate::value::{UnitKind, parse_spice_value};
use crate::{Diagnostic, Error, ImportOptions, ImportOutput, sanitize_schemd_ident};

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
        spec: String,
    },
    CurrentSource {
        raw_name: String,
        pos: String,
        neg: String,
        spec: String,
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
    let (title_from_file, cards) = join_continuation_lines(source);

    let mut warnings = Vec::new();
    let mut errors = Vec::new();

    // Pass 1: parse top-level cards, capturing `.model` types and `.subckt` port headers.
    let mut models: HashMap<String, String> = HashMap::new();
    let mut subckts: HashMap<String, Vec<String>> = HashMap::new();
    let mut elements: Vec<ParsedElement> = Vec::new();
    let mut title_override: Option<String> = None;
    let mut in_subckt_depth = 0usize;

    for card in &cards {
        let trimmed = card.text.trim();
        if trimmed.is_empty() || trimmed.starts_with('*') {
            continue;
        }
        let tokens = tokenize_card(trimmed);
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
                            .take_while(|t| !t.contains('='))
                            .cloned()
                            .collect();
                        subckts.insert(name, ports);
                    }
                }
                ".ends" => {
                    in_subckt_depth = in_subckt_depth.saturating_sub(1);
                }
                ".model" => {
                    if tokens.len() >= 3 {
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
                    if let Some(rest) = trimmed.get(head.len()..) {
                        let t = rest.trim();
                        if !t.is_empty() {
                            title_override = Some(t.to_owned());
                        }
                    }
                }
                ".end" => break,
                // Common simulator analysis/control directives are ignored cleanly.
                ".op" | ".dc" | ".ac" | ".tran" | ".tf" | ".noise" | ".pz" | ".sens"
                | ".options" | ".option" | ".param" | ".params" | ".ic" | ".nodeset" | ".print"
                | ".plot" | ".probe" | ".save" | ".meas" | ".measure" | ".step" | ".temp"
                | ".global" | ".include" | ".inc" | ".lib" | ".control" | ".endc" => {}
                _ => {
                    warnings.push(Diagnostic::warning(
                        "ignored-directive",
                        card.line,
                        format!("ignored SPICE directive '{head}'"),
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
                let k = tokens[3].parse::<f64>().unwrap_or(0.99);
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
                let model = if tokens.len() >= 6
                    && !tokens[5].contains('=')
                    && !tokens[4].contains('=')
                {
                    warnings.push(Diagnostic::warning(
                        "ignored-substrate",
                        card.line,
                        format!(
                            "BJT '{head}' 4th substrate node '{}' omitted in 3-terminal schemd transistor",
                            tokens[4]
                        ),
                    ));
                    tokens[5].clone()
                } else {
                    tokens[4].clone()
                };
                elements.push(ParsedElement::Bjt {
                    raw_name: head.to_owned(),
                    collector: tokens[1].clone(),
                    base: tokens[2].clone(),
                    emitter: tokens[3].clone(),
                    model,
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
                if !tokens[4].eq_ignore_ascii_case(&tokens[3]) {
                    warnings.push(Diagnostic::warning(
                        "ignored-bulk",
                        card.line,
                        format!(
                            "MOSFET '{head}' bulk node '{}' differs from source '{}'; schemd MOSFETs are 3-terminal",
                            tokens[4], tokens[3]
                        ),
                    ));
                }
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
                let spec = tokens[3..].join(" ");
                elements.push(ParsedElement::VoltageSource {
                    raw_name: head.to_owned(),
                    pos: tokens[1].clone(),
                    neg: tokens[2].clone(),
                    spec,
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
                let spec = tokens[3..].join(" ");
                elements.push(ParsedElement::CurrentSource {
                    raw_name: head.to_owned(),
                    pos: tokens[1].clone(),
                    neg: tokens[2].clone(),
                    spec,
                });
            }
            'E' => {
                if tokens.len() < 6 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("VCVS '{head}' requires 4 nodes and a gain"),
                    ));
                    continue;
                }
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
                if tokens.len() < 6 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("VCCS '{head}' requires 4 nodes and transconductance"),
                    ));
                    continue;
                }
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
                    .take_while(|t| !t.contains('='))
                    .collect();
                if positional.len() < 2 {
                    errors.push(Diagnostic::error(
                        "malformed-element",
                        card.line,
                        format!("subcircuit instance '{head}' requires at least one node and subcircuit name"),
                    ));
                    continue;
                }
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
                push_strict(
                    opts.strict,
                    &mut warnings,
                    &mut errors,
                    Diagnostic::warning(
                        "unsupported-element",
                        card.line,
                        format!("unsupported SPICE element '{head}'"),
                    )
                    .with_hint("only structural primitives (R, C, L, K, D, Q, M, J, V, I, E, G, X) are imported"),
                );
            }
        }
    }

    if !errors.is_empty() {
        return Err(Error::Diagnostics(errors));
    }
    if elements.is_empty() {
        return Err(Error::Diagnostics(vec![Diagnostic::error(
            "empty-netlist",
            0,
            "SPICE input contains no importable circuit elements",
        )]));
    }

    // Pass 2: Pair coupled inductors (K cards) into two-winding transformers.
    let mut inductor_by_name: HashMap<String, usize> = HashMap::new();
    for (idx, el) in elements.iter().enumerate() {
        if let ParsedElement::Inductor { raw_name, .. } = el {
            inductor_by_name.insert(raw_name.to_ascii_lowercase(), idx);
        }
    }
    let mut consumed_inductors: BTreeSet<usize> = BTreeSet::new();
    let mut transformers: Vec<(String, usize, usize, f64)> = Vec::new();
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
                    transformers.push((raw_name.clone(), i1, i2, *k));
                }
                _ => {
                    push_strict(
                        opts.strict,
                        &mut warnings,
                        &mut errors,
                        Diagnostic::warning(
                            "unresolved-coupling",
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

    if !errors.is_empty() {
        return Err(Error::Diagnostics(errors));
    }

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
    for (raw_name, i1, i2, k) in &transformers {
        let (
            ParsedElement::Inductor {
                n1: p1,
                n2: p2,
                value: v1,
                ..
            },
            ParsedElement::Inductor {
                n1: s1,
                n2: s2,
                value: v2,
                ..
            },
        ) = (&elements[*i1], &elements[*i2])
        else {
            continue;
        };
        let id = unique_id(raw_name, "T", &mut used_ids);
        let label = match (parse_spice_value(v1), parse_spice_value(v2)) {
            (Some(lp), Some(ls)) if lp.si > 0.0 && ls.si > 0.0 => {
                let ratio = (lp.si / ls.si).sqrt();
                if (ratio - 1.0).abs() < 1e-3 {
                    "1:1".to_owned()
                } else if ratio >= 1.0 {
                    format!("{:.2}:1", ratio)
                        .replace(".00:", ":")
                        .replace("0:", ":")
                } else {
                    format!("1:{:.2}", 1.0 / ratio)
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_owned()
                }
            }
            _ => "1:1".to_owned(),
        };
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
            c.label(label)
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
                spec,
                ..
            } => {
                let id = unique_id(raw_name, "V", &mut used_ids);
                let upper = spec.to_ascii_uppercase();
                let (sty, label) = if upper.starts_with("PULSE") {
                    (SourceType::VoltagePulse, spec.clone())
                } else if upper.starts_with("SIN") || upper.starts_with("AC") {
                    let val = spec
                        .split_whitespace()
                        .nth(1)
                        .and_then(parse_spice_value)
                        .map(|v| v.to_schemd_label(UnitKind::Volt))
                        .unwrap_or_else(|| spec.clone());
                    (SourceType::VoltageAc, val)
                } else {
                    let val_tok = if upper.starts_with("DC ") {
                        spec.split_whitespace().nth(1).unwrap_or("")
                    } else {
                        spec.split_whitespace().next().unwrap_or("")
                    };
                    let val = if val_tok.is_empty() {
                        String::new()
                    } else {
                        format_imported_value(val_tok, UnitKind::Volt)
                    };
                    (SourceType::VoltageDc, val)
                };
                builder = builder.source(&id, |c| {
                    let c = c.color(SemanticColor::Blue).source_type(sty);
                    if label.is_empty() { c } else { c.label(label) }
                });
                register_node(pos, &id, "positive");
                register_node(neg, &id, "negative");
            }
            ParsedElement::CurrentSource {
                raw_name,
                pos,
                neg,
                spec,
                ..
            } => {
                let id = unique_id(raw_name, "I", &mut used_ids);
                let upper = spec.to_ascii_uppercase();
                let (sty, val_tok) = if upper.starts_with("AC") || upper.starts_with("SIN") {
                    (
                        SourceType::CurrentAc,
                        spec.split_whitespace().nth(1).unwrap_or(""),
                    )
                } else if upper.starts_with("DC ") {
                    (
                        SourceType::CurrentDc,
                        spec.split_whitespace().nth(1).unwrap_or(""),
                    )
                } else {
                    (
                        SourceType::CurrentDc,
                        spec.split_whitespace().next().unwrap_or(""),
                    )
                };
                let label = if val_tok.is_empty() {
                    String::new()
                } else {
                    format_imported_value(val_tok, UnitKind::Amp)
                };
                builder = builder.source(&id, |c| {
                    let c = c.color(SemanticColor::Blue).source_type(sty);
                    if label.is_empty() { c } else { c.label(label) }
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
                    c.label(gain.clone())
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
                    c.label(gm.clone())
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

fn push_strict(
    strict: bool,
    warnings: &mut Vec<Diagnostic>,
    errors: &mut Vec<Diagnostic>,
    diag: Diagnostic,
) {
    if strict {
        errors.push(Diagnostic {
            severity: crate::Severity::Error,
            ..diag
        });
    } else {
        warnings.push(diag);
    }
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

fn canonical_spice_node(raw: &str) -> String {
    let t = raw.trim();
    if t == "0" || t.eq_ignore_ascii_case("gnd") {
        "0".to_owned()
    } else {
        t.to_ascii_lowercase()
    }
}

fn format_imported_value(raw: &str, unit: UnitKind) -> String {
    if let Some(val) = parse_spice_value(raw) {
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

/// Join SPICE `+` continuation lines and strip inline `;` comments.
/// Returns `(optional_title, logical_lines)`.
fn join_continuation_lines(source: &str) -> (Option<String>, Vec<LogicalLine>) {
    let mut raw_lines = source.lines().enumerate().peekable();
    let mut title = None;
    let mut cards: Vec<LogicalLine> = Vec::new();

    // In SPICE, line 1 is always the title line (unless empty or starting with a directive/element?
    // Standard SPICE treats line 1 as title; if it starts with `*`, strip leading `*`).
    if let Some((_, first)) = raw_lines.peek().copied() {
        let t = first.trim();
        if let Some(rest) = t.strip_prefix('*') {
            let clean = rest.trim();
            if !clean.is_empty() {
                title = Some(clean.to_owned());
            }
            raw_lines.next();
        } else if !t.is_empty() && !t.starts_with('.') && !looks_like_element_line(t) {
            title = Some(t.to_owned());
            raw_lines.next();
        }
    }

    for (zero_idx, raw) in raw_lines {
        let line_no = zero_idx + 1;
        let stripped = strip_inline_comment(raw).trim();
        if stripped.is_empty() || stripped.starts_with('*') {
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
    }
    (title, cards)
}

fn looks_like_element_line(line: &str) -> bool {
    let tokens = tokenize_card(line);
    if tokens.len() < 3 {
        return false;
    }
    let first = tokens[0]
        .as_bytes()
        .first()
        .map(|b| (*b as char).to_ascii_uppercase());
    matches!(
        first,
        Some('R' | 'C' | 'L' | 'K' | 'D' | 'Q' | 'M' | 'J' | 'V' | 'I' | 'E' | 'G' | 'X')
    ) && tokens[0].len() >= 2
        && tokens[0][1..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn strip_inline_comment(line: &str) -> &str {
    if line.trim_start().starts_with('*') {
        return "";
    }
    // Strip ';' inline comments outside quotes.
    let mut in_quote = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '"' | '\'' => in_quote = !in_quote,
            ';' if !in_quote => return &line[..idx],
            _ => {}
        }
    }
    line
}

/// Tokenize a SPICE card, keeping parenthesized expressions like `PULSE(0 5 0 1n 1n 5u 10u)`
/// intact as a single token.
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
            '(' => {
                paren_depth += 1;
                cur.push(ch);
            }
            ')' => {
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
    tokens
}
