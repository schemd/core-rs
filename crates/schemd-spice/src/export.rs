use crate::{Names, unique};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write;

use schemd_core::{Compiler, Component, Document, Family};

use crate::value::{
    EngineeringValue, format_spice_number, is_spice_waveform_expr, parse_schemd_value,
    parse_turns_ratio,
};
use crate::{
    Diagnostic, Error, ExportOptions, ExportOutput, SpiceDialect, canonical_spice_node,
    sanitize_spice_token,
};

/// Compile `schemd` DSL source and export it to a SPICE netlist.
pub fn export_source(source: &str, opts: &ExportOptions) -> Result<ExportOutput, Error> {
    let mut compiler = Compiler::default();
    let doc = compiler.compile(source)?;
    export_document(&doc, opts)
}

/// Export an already-compiled [`schemd_core::Document`] to a SPICE netlist.
pub fn export_document(doc: &Document<'_>, opts: &ExportOptions) -> Result<ExportOutput, Error> {
    let components = doc.components();
    let nets = doc.nets();

    // 1. Build terminal -> net_index lookup.
    let mut term_to_net = HashMap::with_capacity(doc.wires().len() * 2);
    for (net_idx, net) in nets.iter().enumerate() {
        for t in &net.terminals {
            term_to_net.insert((t.component, t.port), net_idx);
        }
    }

    // 2. Assign deterministic SPICE node names to every net. `used_node_names`
    // holds canonical forms, so names that SPICE reads as one node collide.
    let mut node_map = vec![String::new(); nets.len()];
    let mut has_reference_net = false;
    // Reserve both spellings. Their suffixes (0_2 and GND_2) are distinct.
    let mut used_node_names = Names::with_capacity(nets.len() + 2);
    used_node_names.insert("0".to_owned(), 2);
    used_node_names.insert("gnd".to_owned(), 2);

    // First pass: ground nets -> "0".
    for (net_idx, net) in nets.iter().enumerate() {
        let has_ground = net
            .terminals
            .iter()
            .any(|t| components[t.component].kind == "ground");
        if has_ground {
            node_map[net_idx].push('0');
            has_reference_net = true;
        }
    }

    // Second pass: explicitly named nets and power-rail nets.
    // Without a ground symbol, the first net named `GND` is the reference node.
    for (net_idx, net) in nets.iter().enumerate() {
        if !node_map[net_idx].is_empty() {
            continue;
        }
        let candidate = if let Some(name) = net.name {
            Some(sanitize_spice_token(name, "NET"))
        } else {
            net.terminals.iter().find_map(|t| {
                let c = &components[t.component];
                if c.kind == "power" {
                    let raw = if !c.label.is_empty() {
                        c.label
                    } else {
                        c.option("type").unwrap_or("VCC")
                    };
                    Some(sanitize_spice_token(raw, "VCC").to_ascii_uppercase())
                } else {
                    None
                }
            })
        };
        if let Some(base) = candidate {
            let name = if !has_reference_net && base.eq_ignore_ascii_case("gnd") {
                has_reference_net = true;
                base
            } else {
                unique(base, &mut used_node_names, true)
            };
            node_map[net_idx] = name;
        }
    }

    // Third pass: remaining nets -> N001, N002, ...
    let mut next_net_num = 1usize;
    for slot in &mut node_map {
        if !slot.is_empty() {
            continue;
        }
        loop {
            let name = format!("N{next_net_num:03}");
            next_net_num += 1;
            if let std::collections::hash_map::Entry::Vacant(e) =
                used_node_names.entry(name.to_ascii_lowercase())
            {
                e.insert(2);
                *slot = name;
                break;
            }
        }
    }

    // Helper state for element emission.
    let mut warnings = Vec::new();
    let mut errors = Vec::new();

    // There are only a handful of built-in models. Keep them sorted and
    // store each once even for decks with thousands of identical devices.
    let mut models_used = Vec::new();
    let mut use_model = |model: &'static str| {
        if let Err(i) = models_used.binary_search(&model) {
            models_used.insert(i, model);
        }
    };
    let mut used_refs = Names::with_capacity(components.len());
    let mut driven_power_nets = vec![false; nets.len()];

    // Track nets already driven by an explicit voltage/current source so we
    // don't emit duplicate power-rail sources.
    for (idx, comp) in components.iter().enumerate() {
        if comp.kind == "source" {
            if let Some(&net_idx) = term_to_net.get(&(idx, "positive")) {
                driven_power_nets[net_idx] = true;
            }
        }
    }

    let mut report = |diag: Diagnostic| {
        if opts.strict {
            errors.push(Diagnostic {
                severity: crate::Severity::Error,
                ..diag
            });
        } else {
            warnings.push(diag);
        }
    };

    // Stream cards in source order.
    let mut deck = String::with_capacity(components.len() * 36 + 128);
    let title = opts
        .title
        .as_deref()
        .unwrap_or_else(|| doc.title())
        .replace(['\r', '\n'], " ");
    writeln!(deck, "* {title}").unwrap();
    let dialect_name = match opts.dialect {
        SpiceDialect::NgSpice => "ngspice",
        SpiceDialect::LtSpice => "ltspice",
    };
    writeln!(
        deck,
        "* Generated by schemd-spice {} ({dialect_name})",
        env!("CARGO_PKG_VERSION")
    )
    .unwrap();
    writeln!(deck).unwrap();

    for (idx, comp) in components.iter().enumerate() {
        let mut pin = |port: &str, report: &mut dyn FnMut(Diagnostic)| {
            if let Some(&net_idx) = term_to_net.get(&(idx, port)) {
                Cow::Borrowed(node_map[net_idx].as_str())
            } else {
                let base = format!(
                    "NC_{}_{}",
                    sanitize_spice_token(comp.id, "C"),
                    sanitize_spice_token(port, "P")
                );
                let floating = unique(base, &mut used_node_names, true);
                report(
                    Diagnostic::warning(
                        "floating-pin",
                        comp.line,
                        format!(
                            "unconnected terminal {}.{}; assigned floating node {floating}",
                            comp.id, port
                        ),
                    )
                    .with_hint("wire this terminal to a net or ground"),
                );
                Cow::Owned(floating)
            }
        };
        match comp.kind {
            "ground" | "junction" => {}
            "power" => {
                // If a power rail carries a parseable voltage (e.g. "+5V", "3.3V")
                // and no explicit source drives that net, emit a DC supply source.
                if let Some(&net_idx) = term_to_net.get(&(idx, "in")) {
                    let node = &node_map[net_idx];
                    if canonical_spice_node(node) != "0" && !driven_power_nets[net_idx] {
                        if let Some(val) = parse_schemd_value(comp.label) {
                            check_unit(comp, VOLT, &mut report);
                            let r = unique_spice_ref('V', comp.id, &mut used_refs);
                            writeln!(deck, "{r} {node} 0 DC {}", val.to_spice()).unwrap();
                            driven_power_nets[net_idx] = true;
                        }
                    }
                }
            }
            "port" | "testpoint" | "connector" => {
                let port_name = if comp.kind == "testpoint" {
                    "node"
                } else {
                    "in"
                };
                if let Some(&net_idx) = term_to_net.get(&(idx, port_name)) {
                    let node = &node_map[net_idx];
                    writeln!(deck, "* {} {} -> node {}", comp.kind, comp.id, node).unwrap();
                }
            }
            "resistor" => {
                let r = unique_spice_ref('R', comp.id, &mut used_refs);
                let n1 = pin("in", &mut report);
                let n2 = pin("out", &mut report);
                let val = extract_passive_value(comp, "1k", OHM, &mut report);
                if comp.option("type").is_some_and(|t| t != "fixed") {
                    writeln!(
                        deck,
                        "* {} is a {} resistor modeled as fixed resistance",
                        comp.id,
                        comp.option("type").unwrap_or("fixed")
                    )
                    .unwrap();
                }
                writeln!(deck, "{r} {n1} {n2} {val}").unwrap();
            }
            "capacitor" => {
                let c = unique_spice_ref('C', comp.id, &mut used_refs);
                let n1 = pin("in", &mut report);
                let n2 = pin("out", &mut report);
                let val = extract_passive_value(comp, "1u", FARAD, &mut report);
                writeln!(deck, "{c} {n1} {n2} {val}").unwrap();
            }
            "inductor" => {
                let l = unique_spice_ref('L', comp.id, &mut used_refs);
                let n1 = pin("in", &mut report);
                let n2 = pin("out", &mut report);
                let val = extract_passive_value(comp, "1m", HENRY, &mut report);
                writeln!(deck, "{l} {n1} {n2} {val}").unwrap();
            }
            "transformer" => {
                let base = sanitize_spice_token(comp.id, "T");
                let lp_ref = unique_spice_ref('L', &format!("L_{base}_P"), &mut used_refs);
                let ls_ref = unique_spice_ref('L', &format!("L_{base}_S"), &mut used_refs);
                let k_ref = unique_spice_ref('K', &format!("K_{base}"), &mut used_refs);
                let p_in = pin("primary-in", &mut report);
                let p_out = pin("primary-out", &mut report);
                let s_in = pin("secondary-in", &mut report);
                let s_out = pin("secondary-out", &mut report);

                let (lp_val, ls_val) = if let Some((n1, n2)) = parse_turns_ratio(comp.label) {
                    let ratio = n2 / n1;
                    let lp = 1e-3;
                    let ls = lp * ratio * ratio;
                    (format_spice_number(lp), format_spice_number(ls))
                } else {
                    if !comp.label.is_empty() {
                        report(
                            Diagnostic::warning(
                                "unparsed-value",
                                comp.line,
                                format!(
                                    "transformer {} label '{}' is not a turns ratio (N1:N2); defaulting to 1:1 (1mH / 1mH)",
                                    comp.id, comp.label
                                ),
                            )
                            .with_hint("use a turns ratio label such as \"2:1\""),
                        );
                    }
                    ("1m".to_owned(), "1m".to_owned())
                };
                let k_mag = if comp.option("core") == Some("air") {
                    "0.85"
                } else {
                    "0.99"
                };
                writeln!(deck, "{lp_ref} {p_in} {p_out} {lp_val}").unwrap();
                if comp.option("dots") == Some("opposite") {
                    // Swap secondary winding polarity for opposite dot orientation.
                    writeln!(deck, "{ls_ref} {s_out} {s_in} {ls_val}").unwrap();
                } else {
                    writeln!(deck, "{ls_ref} {s_in} {s_out} {ls_val}").unwrap();
                }
                writeln!(deck, "{k_ref} {lp_ref} {ls_ref} {k_mag}").unwrap();
            }
            "diode" => {
                let ty = comp.option("type").unwrap_or("standard");
                if matches!(ty, "scr" | "triac") {
                    report(
                        Diagnostic::warning(
                            "unsupported-variant",
                            comp.line,
                            format!(
                                "diode {} variant '{ty}' has no primitive SPICE card",
                                comp.id
                            ),
                        )
                        .with_hint("model SCR/TRIAC devices with an explicit .subckt"),
                    );
                    writeln!(deck, "* Skipped diode:{id} [type={ty}]", id = comp.id).unwrap();
                    continue;
                }
                let d = unique_spice_ref('D', comp.id, &mut used_refs);
                let anode = pin("anode", &mut report);
                let cathode = pin("cathode", &mut report);
                let model = match ty {
                    "schottky" => "D_SCHOTTKY",
                    "zener" => "D_ZENER",
                    "led" => "D_LED",
                    _ => "D_STD",
                };
                use_model(model);
                writeln!(deck, "{d} {anode} {cathode} {model}").unwrap();
            }
            "transistor" => {
                let ty = comp.option("type").unwrap_or("npn");
                match ty {
                    "npn" | "pnp" => {
                        let q = unique_spice_ref('Q', comp.id, &mut used_refs);
                        let c = pin("collector", &mut report);
                        let b = pin("base", &mut report);
                        let e = pin("emitter", &mut report);
                        let model = if ty == "pnp" { "Q_PNP" } else { "Q_NPN" };
                        use_model(model);
                        writeln!(deck, "{q} {c} {b} {e} {model}").unwrap();
                    }
                    "nmos" | "pmos" => {
                        let m = unique_spice_ref('M', comp.id, &mut used_refs);
                        let d = pin("drain", &mut report);
                        let g = pin("gate", &mut report);
                        let s = pin("source", &mut report);
                        let model = if ty == "pmos" { "M_PMOS" } else { "M_NMOS" };
                        use_model(model);
                        writeln!(deck, "{m} {d} {g} {s} {s} {model}").unwrap();
                    }
                    "njfet" | "pjfet" => {
                        let j = unique_spice_ref('J', comp.id, &mut used_refs);
                        let d = pin("drain", &mut report);
                        let g = pin("gate", &mut report);
                        let s = pin("source", &mut report);
                        let model = if ty == "pjfet" { "J_PJFET" } else { "J_NJFET" };
                        use_model(model);
                        writeln!(deck, "{j} {d} {g} {s} {model}").unwrap();
                    }
                    _ => {
                        report(
                            Diagnostic::warning(
                                "unsupported-variant",
                                comp.line,
                                format!(
                                    "transistor {} variant '{ty}' has no built-in SPICE primitive",
                                    comp.id
                                ),
                            )
                            .with_hint("model IGBT devices with a vendor .subckt"),
                        );
                        writeln!(deck, "* Skipped transistor:{} [type={ty}]", comp.id).unwrap();
                    }
                }
            }
            "source" => {
                let ty = comp.option("type").unwrap_or("voltage-dc");
                match ty {
                    "voltage-dc" | "battery" => {
                        let v = unique_spice_ref('V', comp.id, &mut used_refs);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let spec = extract_source_spec(comp, "DC", "5", VOLT, &mut report);
                        writeln!(deck, "{v} {p} {n} {spec}").unwrap();
                    }
                    "voltage-ac" => {
                        let v = unique_spice_ref('V', comp.id, &mut used_refs);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let spec = extract_source_spec(comp, "AC", "1", VOLT, &mut report);
                        writeln!(deck, "{v} {p} {n} {spec}").unwrap();
                    }
                    "voltage-pulse" => {
                        let v = unique_spice_ref('V', comp.id, &mut used_refs);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let spec = if let Some(explicit) =
                            format_explicit_dc_ac_spec(comp, VOLT, &mut report)
                        {
                            explicit
                        } else if is_spice_waveform_expr(comp.label) {
                            sanitize_spice_expr(comp.label)
                        } else if let Some(val) = parse_schemd_value(comp.label) {
                            check_unit(comp, VOLT, &mut report);
                            format!("PULSE(0 {} 0 1n 1n 5u 10u)", val.to_spice())
                        } else {
                            report(Diagnostic::warning(
                                "default-waveform",
                                comp.line,
                                format!(
                                    "pulse source {} has no PULSE(...) waveform; using PULSE(0 5 0 1n 1n 5u 10u)",
                                    comp.id
                                ),
                            ));
                            "PULSE(0 5 0 1n 1n 5u 10u)".to_owned()
                        };
                        writeln!(deck, "{v} {p} {n} {spec}").unwrap();
                    }
                    "current-dc" => {
                        let i = unique_spice_ref('I', comp.id, &mut used_refs);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let spec = extract_source_spec(comp, "DC", "1m", AMP, &mut report);
                        writeln!(deck, "{i} {p} {n} {spec}").unwrap();
                    }
                    "current-ac" => {
                        let i = unique_spice_ref('I', comp.id, &mut used_refs);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let spec = extract_source_spec(comp, "AC", "1m", AMP, &mut report);
                        writeln!(deck, "{i} {p} {n} {spec}").unwrap();
                    }
                    "vcvs" => {
                        let e = unique_spice_ref('E', comp.id, &mut used_refs);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let cp = pin("control-positive", &mut report);
                        let cn = pin("control-negative", &mut report);
                        let gain = extract_passive_value(comp, "1", NO_UNIT, &mut report);
                        writeln!(deck, "{e} {p} {n} {cp} {cn} {gain}").unwrap();
                    }
                    "vccs" => {
                        let g = unique_spice_ref('G', comp.id, &mut used_refs);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let cp = pin("control-positive", &mut report);
                        let cn = pin("control-negative", &mut report);
                        let gm = extract_passive_value(comp, "1m", SIEMENS, &mut report);
                        writeln!(deck, "{g} {p} {n} {cp} {cn} {gm}").unwrap();
                    }
                    "ccvs" | "cccs" => {
                        let vsense =
                            unique_spice_ref('V', &format!("VSENSE_{}", comp.id), &mut used_refs);
                        let cp = pin("control-positive", &mut report);
                        let cn = pin("control-negative", &mut report);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let unit = if ty == "ccvs" { OHM } else { NO_UNIT };
                        let gain = extract_passive_value(comp, "1", unit, &mut report);
                        let prefix = if ty == "ccvs" { 'H' } else { 'F' };
                        let elem = unique_spice_ref(prefix, comp.id, &mut used_refs);
                        writeln!(deck, "{vsense} {cp} {cn} DC 0").unwrap();
                        writeln!(deck, "{elem} {p} {n} {vsense} {gain}").unwrap();
                    }
                    _ => {
                        report(Diagnostic::warning(
                            "unsupported-variant",
                            comp.line,
                            format!("unsupported source variant '{ty}' on {}", comp.id),
                        ));
                    }
                }
            }
            "amplifier" => {
                let inp = pin("positive", &mut report);
                let inm = pin("negative", &mut report);
                let out = pin("out", &mut report);
                if opts.include_models {
                    let x = unique_spice_ref('X', comp.id, &mut used_refs);
                    use_model("SCHEMD_OPAMP");
                    writeln!(deck, "{x} {inp} {inm} {out} SCHEMD_OPAMP").unwrap();
                } else {
                    let e = unique_spice_ref('E', comp.id, &mut used_refs);
                    writeln!(
                        deck,
                        "{e} {out} 0 {inp} {inm} {}",
                        format_spice_number(opts.default_opamp_gain)
                    )
                    .unwrap();
                }
            }
            "switch" => {
                let ty = comp.option("type").unwrap_or("spst");
                match ty {
                    "spst" | "pushbutton" => {
                        let r = unique_spice_ref('R', comp.id, &mut used_refs);
                        let n1 = pin("in", &mut report);
                        let n2 = pin("out", &mut report);
                        writeln!(deck, "{r} {n1} {n2} 1G ; open switch {}", comp.id).unwrap();
                    }
                    "spst-closed" | "pushbutton-nc" => {
                        let r = unique_spice_ref('R', comp.id, &mut used_refs);
                        let n1 = pin("in", &mut report);
                        let n2 = pin("out", &mut report);
                        writeln!(deck, "{r} {n1} {n2} 1m ; closed switch {}", comp.id).unwrap();
                    }
                    _ => {
                        report(Diagnostic::warning(
                            "unsupported-variant",
                            comp.line,
                            format!(
                                "switch {} variant '{ty}' requires a custom SPICE model",
                                comp.id
                            ),
                        ));
                        writeln!(deck, "* Skipped switch:{} [type={ty}]", comp.id).unwrap();
                    }
                }
            }
            "protection" => {
                let r = unique_spice_ref('R', comp.id, &mut used_refs);
                let n1 = pin("in", &mut report);
                let n2 = pin("out", &mut report);
                writeln!(
                    deck,
                    "{r} {n1} {n2} 1m ; {} {}",
                    comp.option("type").unwrap_or("fuse"),
                    comp.id
                )
                .unwrap();
            }
            "meter" => {
                let ty = comp.option("type").unwrap_or("voltmeter");
                let n1 = pin("in", &mut report);
                let n2 = pin("out", &mut report);
                if ty == "ammeter" {
                    let v = unique_spice_ref('V', comp.id, &mut used_refs);
                    writeln!(deck, "{v} {n1} {n2} DC 0 ; ammeter {}", comp.id).unwrap();
                } else {
                    let r = unique_spice_ref('R', comp.id, &mut used_refs);
                    writeln!(deck, "{r} {n1} {n2} 1G ; voltmeter {}", comp.id).unwrap();
                }
            }
            "load" => {
                let ty = comp.option("type").unwrap_or("lamp");
                let default_r = match ty {
                    "speaker" => "8",
                    "buzzer" => "32",
                    _ => "100",
                };
                let r = unique_spice_ref('R', comp.id, &mut used_refs);
                let n1 = pin("in", &mut report);
                let n2 = pin("out", &mut report);
                let val = extract_passive_value(comp, default_r, OHM, &mut report);
                writeln!(deck, "{r} {n1} {n2} {val} ; {ty} load {}", comp.id).unwrap();
            }
            _ => {
                let reason = match comp.family {
                    Family::Electrical => format!(
                        "electrical component {}:{} has no built-in SPICE primitive",
                        comp.kind, comp.id
                    ),
                    _ => format!(
                        "non-electrical component {}:{} ({:?}) cannot be represented in SPICE",
                        comp.kind, comp.id, comp.family
                    ),
                };
                report(
                    Diagnostic::warning("unsupported-kind", comp.line, reason)
                        .with_hint("remove non-SPICE components or disable strict mode"),
                );
                writeln!(deck, "* Skipped {}:{}", comp.kind, comp.id).unwrap();
            }
        }
    }

    if !errors.is_empty() {
        return Err(Error::Diagnostics(errors));
    }

    let mut out = deck;
    if opts.include_models && !models_used.is_empty() {
        writeln!(out).unwrap();
        writeln!(out, "* Default device models").unwrap();
        for model in &models_used {
            emit_model_card(&mut out, model, opts.default_opamp_gain);
        }
    }

    writeln!(out).unwrap();
    writeln!(out, ".end").unwrap();

    Ok(ExportOutput {
        netlist: out,
        warnings,
        node_map: node_map.into_iter().enumerate().collect(),
    })
}

/// Unit spellings that fit a part, in lowercase, and their name in a message.
/// A label without a unit fits every part.
type Units = (&'static [&'static str], &'static str);
const OHM: Units = (&["ohm", "ohms", "r"], "a resistance in \\Omega");
const FARAD: Units = (&["f"], "a capacitance in F");
const HENRY: Units = (&["h"], "an inductance in H");
const VOLT: Units = (&["v", "vdc", "vac"], "a voltage in V");
const AMP: Units = (&["a", "adc", "aac"], "a current in A");
const SIEMENS: Units = (&["s"], "a transconductance in S");
const NO_UNIT: Units = (&[], "a gain without a unit");

/// Report a label whose number was read but whose unit belongs to another
/// quantity. SPICE cards carry no units, so `2.2 V` would become 2.2 ohms.
fn check_unit(
    comp: &Component<'_>,
    (accepted, expected): Units,
    report: &mut impl FnMut(Diagnostic),
) {
    let unit = crate::value::label_unit(comp.label);
    if !unit.is_empty() && !accepted.contains(&unit.to_ascii_lowercase().as_str()) {
        report(
            Diagnostic::warning(
                "unit-mismatch",
                comp.line,
                format!(
                    "{} {} label '{}' is not {expected}; only its number is exported",
                    comp.kind, comp.id, comp.label
                ),
            )
            .with_hint("use a unit that fits the part, or leave the unit out"),
        );
    }
}

fn extract_passive_value(
    comp: &Component<'_>,
    default_spice: &str,
    units: Units,
    report: &mut impl FnMut(Diagnostic),
) -> String {
    if let Some(EngineeringValue { si }) = parse_schemd_value(comp.label) {
        check_unit(comp, units, report);
        format_spice_number(si)
    } else {
        let msg = if comp.label.is_empty() {
            format!(
                "{} {} has no value label; defaulting to {default_spice}",
                comp.kind, comp.id
            )
        } else {
            format!(
                "{} {} label '{}' is not a valid engineering value; defaulting to {default_spice}",
                comp.kind, comp.id, comp.label
            )
        };
        report(
            Diagnostic::warning("missing-value", comp.line, msg)
                .with_hint("add an engineering value label such as \"10 k\\Omega\" or \"100 nF\""),
        );
        default_spice.to_owned()
    }
}

fn sanitize_spice_expr(label: &str) -> String {
    label.trim().replace(['\r', '\n'], " ")
}

/// Normalize a simple `DC <value>` or `AC <value>` source label (such as
/// `"AC 1 V"`, `"DC 5 mV"`, `"DC 1 MV"`) into valid SPICE (`"AC 1"`, `"DC 5m"`,
/// `"DC 1Meg"`) while checking its unit. Compound specs like `"DC 5 AC 1"` or
/// `"AC 1 45"` return `None` so they pass through verbatim.
fn format_explicit_dc_ac_spec(
    comp: &Component<'_>,
    units: Units,
    report: &mut impl FnMut(Diagnostic),
) -> Option<String> {
    let trimmed = comp.label.trim();
    let (prefix, _) = trimmed.split_once(char::is_whitespace)?;
    let explicit_mode = if prefix.eq_ignore_ascii_case("dc") {
        "DC"
    } else if prefix.eq_ignore_ascii_case("ac") {
        "AC"
    } else {
        return None;
    };
    let val = parse_schemd_value(trimmed)?;
    check_unit(comp, units, report);
    Some(format!("{explicit_mode} {}", val.to_spice()))
}

fn extract_source_spec(
    comp: &Component<'_>,
    mode: &str,
    default_mag: &str,
    units: Units,
    report: &mut impl FnMut(Diagnostic),
) -> String {
    if let Some(explicit) = format_explicit_dc_ac_spec(comp, units, report) {
        return explicit;
    }
    if is_spice_waveform_expr(comp.label) {
        return sanitize_spice_expr(comp.label);
    }
    if let Some(val) = parse_schemd_value(comp.label) {
        check_unit(comp, units, report);
        format!("{mode} {}", val.to_spice())
    } else {
        let msg = if comp.label.is_empty() {
            format!(
                "source {} has no value label; defaulting to {mode} {default_mag}",
                comp.id
            )
        } else {
            format!(
                "source {} label '{}' is not a parseable value; defaulting to {mode} {default_mag}",
                comp.id, comp.label
            )
        };
        report(
            Diagnostic::warning("missing-value", comp.line, msg).with_hint(
                "set a value label like \"5 V\" or a SPICE expression like \"SIN(0 1 1k)\"",
            ),
        );
        format!("{mode} {default_mag}")
    }
}

fn emit_model_card(out: &mut String, name: &str, opamp_gain: f64) {
    match name {
        "D_STD" => writeln!(out, ".model D_STD D(IS=1e-14 N=1 RS=0.5)").unwrap(),
        "D_SCHOTTKY" => writeln!(out, ".model D_SCHOTTKY D(IS=1e-6 N=1.05 RS=0.2)").unwrap(),
        "D_ZENER" => writeln!(out, ".model D_ZENER D(IS=1e-14 BV=5.1 IBV=5m)").unwrap(),
        "D_LED" => writeln!(out, ".model D_LED D(IS=1e-20 N=2.0 RS=2)").unwrap(),
        "Q_NPN" => writeln!(out, ".model Q_NPN NPN(BF=100 IS=1e-14 VAF=100)").unwrap(),
        "Q_PNP" => writeln!(out, ".model Q_PNP PNP(BF=100 IS=1e-14 VAF=100)").unwrap(),
        "M_NMOS" => writeln!(out, ".model M_NMOS NMOS(LEVEL=1 VTO=1.0 KP=2e-3)").unwrap(),
        "M_PMOS" => writeln!(out, ".model M_PMOS PMOS(LEVEL=1 VTO=-1.0 KP=1e-3)").unwrap(),
        "J_NJFET" => writeln!(out, ".model J_NJFET NJF(VTO=-2.0 BETA=1e-3)").unwrap(),
        "J_PJFET" => writeln!(out, ".model J_PJFET PJF(VTO=2.0 BETA=1e-3)").unwrap(),
        "SCHEMD_OPAMP" => {
            writeln!(out, ".subckt SCHEMD_OPAMP inp inm out").unwrap();
            writeln!(out, "Rin inp inm 10Meg").unwrap();
            writeln!(
                out,
                "Egain nint 0 inp inm {}",
                format_spice_number(opamp_gain)
            )
            .unwrap();
            writeln!(out, "Rout nint out 50").unwrap();
            writeln!(out, ".ends SCHEMD_OPAMP").unwrap();
        }
        _ => {}
    }
}

fn unique_spice_ref(prefix: char, id: &str, used: &mut Names) -> String {
    let clean = sanitize_spice_token(id, "X");
    let base = if clean
        .as_bytes()
        .first()
        .is_some_and(|b| (*b as char).eq_ignore_ascii_case(&prefix))
    {
        clean
    } else {
        format!("{prefix}_{clean}")
    };
    // SPICE device names are case-insensitive, but `gnd` is not special in them.
    unique(base, used, true)
}
