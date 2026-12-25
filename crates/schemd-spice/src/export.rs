use std::collections::{BTreeMap, BTreeSet, HashMap};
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
    let mut term_to_net: HashMap<(usize, &str), usize> = HashMap::new();
    for (net_idx, net) in nets.iter().enumerate() {
        for t in &net.terminals {
            term_to_net.insert((t.component, t.port), net_idx);
        }
    }

    // 2. Assign deterministic SPICE node names to every net. `used_node_names`
    // holds canonical forms, so names that SPICE reads as one node collide.
    let mut node_map: BTreeMap<usize, String> = BTreeMap::new();
    let mut used_node_names: BTreeSet<String> = BTreeSet::new();
    used_node_names.insert("0".to_owned());

    // First pass: ground nets -> "0".
    for (net_idx, net) in nets.iter().enumerate() {
        let has_ground = net
            .terminals
            .iter()
            .any(|t| components[t.component].kind == "ground");
        if has_ground {
            node_map.insert(net_idx, "0".to_owned());
        }
    }

    // Without a ground symbol, the first net named `GND` is the reference node.
    let mut has_reference_net = !node_map.is_empty();

    // Second pass: explicitly named nets and power-rail nets.
    for (net_idx, net) in nets.iter().enumerate() {
        if node_map.contains_key(&net_idx) {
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
                uniquify_name(&base, &mut used_node_names, canonical_spice_node)
            };
            node_map.insert(net_idx, name);
        }
    }

    // Third pass: remaining nets -> N001, N002, ...
    let mut next_net_num = 1usize;
    for net_idx in 0..nets.len() {
        if node_map.contains_key(&net_idx) {
            continue;
        }
        loop {
            let name = format!("N{next_net_num:03}");
            next_net_num += 1;
            if used_node_names.insert(canonical_spice_node(&name)) {
                node_map.insert(net_idx, name);
                break;
            }
        }
    }

    // Helper state for element emission.
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    let mut models_used: BTreeSet<&'static str> = BTreeSet::new();
    let mut used_refs: BTreeSet<String> = BTreeSet::new();
    let mut driven_power_nets: BTreeSet<String> = BTreeSet::new();

    // Track nets already driven by an explicit voltage/current source so we
    // don't emit duplicate power-rail sources.
    for (idx, comp) in components.iter().enumerate() {
        if comp.kind == "source" {
            if let Some(&net_idx) = term_to_net.get(&(idx, "positive")) {
                if let Some(node) = node_map.get(&net_idx) {
                    driven_power_nets.insert(node.clone());
                }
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

    // 3. Emit SPICE cards for every component in source order.
    for (idx, comp) in components.iter().enumerate() {
        let mut pin = |port: &str, report: &mut dyn FnMut(Diagnostic)| -> String {
            if let Some(&net_idx) = term_to_net.get(&(idx, port)) {
                node_map[&net_idx].clone()
            } else {
                let base = format!(
                    "NC_{}_{}",
                    sanitize_spice_token(comp.id, "C"),
                    sanitize_spice_token(port, "P")
                );
                let floating = uniquify_name(&base, &mut used_node_names, canonical_spice_node);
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
                floating
            }
        };
        match comp.kind {
            "ground" | "junction" => {}
            "power" => {
                // If a power rail carries a parseable voltage (e.g. "+5V", "3.3V")
                // and no explicit source drives that net, emit a DC supply source.
                if let Some(&net_idx) = term_to_net.get(&(idx, "in")) {
                    let node = node_map[&net_idx].clone();
                    if canonical_spice_node(&node) != "0" && !driven_power_nets.contains(&node) {
                        if let Some(val) = parse_schemd_value(comp.label) {
                            check_unit(comp, VOLT, &mut report);
                            let r = unique_spice_ref('V', comp.id, &mut used_refs);
                            lines.push(format!("{r} {node} 0 DC {}", val.to_spice()));
                            driven_power_nets.insert(node);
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
                    let node = &node_map[&net_idx];
                    lines.push(format!("* {} {} -> node {}", comp.kind, comp.id, node));
                }
            }
            "resistor" => {
                let r = unique_spice_ref('R', comp.id, &mut used_refs);
                let n1 = pin("in", &mut report);
                let n2 = pin("out", &mut report);
                let val = extract_passive_value(comp, "1k", OHM, &mut report);
                if comp.option("type").is_some_and(|t| t != "fixed") {
                    lines.push(format!(
                        "* {} is a {} resistor modeled as fixed resistance",
                        comp.id,
                        comp.option("type").unwrap_or("fixed")
                    ));
                }
                lines.push(format!("{r} {n1} {n2} {val}"));
            }
            "capacitor" => {
                let c = unique_spice_ref('C', comp.id, &mut used_refs);
                let n1 = pin("in", &mut report);
                let n2 = pin("out", &mut report);
                let val = extract_passive_value(comp, "1u", FARAD, &mut report);
                lines.push(format!("{c} {n1} {n2} {val}"));
            }
            "inductor" => {
                let l = unique_spice_ref('L', comp.id, &mut used_refs);
                let n1 = pin("in", &mut report);
                let n2 = pin("out", &mut report);
                let val = extract_passive_value(comp, "1m", HENRY, &mut report);
                lines.push(format!("{l} {n1} {n2} {val}"));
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
                lines.push(format!("{lp_ref} {p_in} {p_out} {lp_val}"));
                if comp.option("dots") == Some("opposite") {
                    // Swap secondary winding polarity for opposite dot orientation.
                    lines.push(format!("{ls_ref} {s_out} {s_in} {ls_val}"));
                } else {
                    lines.push(format!("{ls_ref} {s_in} {s_out} {ls_val}"));
                }
                lines.push(format!("{k_ref} {lp_ref} {ls_ref} {k_mag}"));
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
                    lines.push(format!("* Skipped diode:{id} [type={ty}]", id = comp.id));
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
                models_used.insert(model);
                lines.push(format!("{d} {anode} {cathode} {model}"));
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
                        models_used.insert(model);
                        lines.push(format!("{q} {c} {b} {e} {model}"));
                    }
                    "nmos" | "pmos" => {
                        let m = unique_spice_ref('M', comp.id, &mut used_refs);
                        let d = pin("drain", &mut report);
                        let g = pin("gate", &mut report);
                        let s = pin("source", &mut report);
                        let model = if ty == "pmos" { "M_PMOS" } else { "M_NMOS" };
                        models_used.insert(model);
                        lines.push(format!("{m} {d} {g} {s} {s} {model}"));
                    }
                    "njfet" | "pjfet" => {
                        let j = unique_spice_ref('J', comp.id, &mut used_refs);
                        let d = pin("drain", &mut report);
                        let g = pin("gate", &mut report);
                        let s = pin("source", &mut report);
                        let model = if ty == "pjfet" { "J_PJFET" } else { "J_NJFET" };
                        models_used.insert(model);
                        lines.push(format!("{j} {d} {g} {s} {model}"));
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
                        lines.push(format!("* Skipped transistor:{} [type={ty}]", comp.id));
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
                        lines.push(format!("{v} {p} {n} {spec}"));
                    }
                    "voltage-ac" => {
                        let v = unique_spice_ref('V', comp.id, &mut used_refs);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let spec = extract_source_spec(comp, "AC", "1", VOLT, &mut report);
                        lines.push(format!("{v} {p} {n} {spec}"));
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
                        lines.push(format!("{v} {p} {n} {spec}"));
                    }
                    "current-dc" => {
                        let i = unique_spice_ref('I', comp.id, &mut used_refs);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let spec = extract_source_spec(comp, "DC", "1m", AMP, &mut report);
                        lines.push(format!("{i} {p} {n} {spec}"));
                    }
                    "current-ac" => {
                        let i = unique_spice_ref('I', comp.id, &mut used_refs);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let spec = extract_source_spec(comp, "AC", "1m", AMP, &mut report);
                        lines.push(format!("{i} {p} {n} {spec}"));
                    }
                    "vcvs" => {
                        let e = unique_spice_ref('E', comp.id, &mut used_refs);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let cp = pin("control-positive", &mut report);
                        let cn = pin("control-negative", &mut report);
                        let gain = extract_passive_value(comp, "1", NO_UNIT, &mut report);
                        lines.push(format!("{e} {p} {n} {cp} {cn} {gain}"));
                    }
                    "vccs" => {
                        let g = unique_spice_ref('G', comp.id, &mut used_refs);
                        let p = pin("positive", &mut report);
                        let n = pin("negative", &mut report);
                        let cp = pin("control-positive", &mut report);
                        let cn = pin("control-negative", &mut report);
                        let gm = extract_passive_value(comp, "1m", SIEMENS, &mut report);
                        lines.push(format!("{g} {p} {n} {cp} {cn} {gm}"));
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
                        lines.push(format!("{vsense} {cp} {cn} DC 0"));
                        lines.push(format!("{elem} {p} {n} {vsense} {gain}"));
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
                    models_used.insert("SCHEMD_OPAMP");
                    lines.push(format!("{x} {inp} {inm} {out} SCHEMD_OPAMP"));
                } else {
                    let e = unique_spice_ref('E', comp.id, &mut used_refs);
                    lines.push(format!(
                        "{e} {out} 0 {inp} {inm} {}",
                        format_spice_number(opts.default_opamp_gain)
                    ));
                }
            }
            "switch" => {
                let ty = comp.option("type").unwrap_or("spst");
                match ty {
                    "spst" | "pushbutton" => {
                        let r = unique_spice_ref('R', comp.id, &mut used_refs);
                        let n1 = pin("in", &mut report);
                        let n2 = pin("out", &mut report);
                        lines.push(format!("{r} {n1} {n2} 1G ; open switch {}", comp.id));
                    }
                    "spst-closed" | "pushbutton-nc" => {
                        let r = unique_spice_ref('R', comp.id, &mut used_refs);
                        let n1 = pin("in", &mut report);
                        let n2 = pin("out", &mut report);
                        lines.push(format!("{r} {n1} {n2} 1m ; closed switch {}", comp.id));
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
                        lines.push(format!("* Skipped switch:{} [type={ty}]", comp.id));
                    }
                }
            }
            "protection" => {
                let r = unique_spice_ref('R', comp.id, &mut used_refs);
                let n1 = pin("in", &mut report);
                let n2 = pin("out", &mut report);
                lines.push(format!(
                    "{r} {n1} {n2} 1m ; {} {}",
                    comp.option("type").unwrap_or("fuse"),
                    comp.id
                ));
            }
            "meter" => {
                let ty = comp.option("type").unwrap_or("voltmeter");
                let n1 = pin("in", &mut report);
                let n2 = pin("out", &mut report);
                if ty == "ammeter" {
                    let v = unique_spice_ref('V', comp.id, &mut used_refs);
                    lines.push(format!("{v} {n1} {n2} DC 0 ; ammeter {}", comp.id));
                } else {
                    let r = unique_spice_ref('R', comp.id, &mut used_refs);
                    lines.push(format!("{r} {n1} {n2} 1G ; voltmeter {}", comp.id));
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
                lines.push(format!("{r} {n1} {n2} {val} ; {ty} load {}", comp.id));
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
                lines.push(format!("* Skipped {}:{}", comp.kind, comp.id));
            }
        }
    }

    if !errors.is_empty() {
        return Err(Error::Diagnostics(errors));
    }

    // 4. Assemble final deterministic SPICE deck.
    let mut out = String::new();
    let title = opts
        .title
        .as_deref()
        .unwrap_or_else(|| doc.title())
        .replace(['\r', '\n'], " ");
    writeln!(out, "* {title}").unwrap();
    let dialect_name = match opts.dialect {
        SpiceDialect::NgSpice => "ngspice",
        SpiceDialect::LtSpice => "ltspice",
    };
    writeln!(
        out,
        "* Generated by schemd-spice {} ({dialect_name})",
        env!("CARGO_PKG_VERSION")
    )
    .unwrap();
    writeln!(out).unwrap();

    for line in &lines {
        writeln!(out, "{line}").unwrap();
    }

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
        node_map,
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

fn unique_spice_ref(prefix: char, id: &str, used: &mut BTreeSet<String>) -> String {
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
    uniquify_name(&base, used, str::to_ascii_lowercase)
}

/// Return `base`, or `base` with the first free numeric suffix, such that its
/// `canonical` form is not in `used` yet, and record that form.
fn uniquify_name(base: &str, used: &mut BTreeSet<String>, canonical: fn(&str) -> String) -> String {
    if used.insert(canonical(base)) {
        return base.to_owned();
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}_{n}");
        if used.insert(canonical(&candidate)) {
            return candidate;
        }
        n += 1;
    }
}
