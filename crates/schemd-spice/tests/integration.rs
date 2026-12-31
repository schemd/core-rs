use schemd_core::Compiler;
use schemd_spice::value::{UnitKind, format_spice_number, parse_schemd_value, parse_spice_value};
use schemd_spice::{
    Error, ExportOptions, ImportOptions, ImportOutput, Severity, SpiceDialect, export_source,
    import_spice,
};

#[test]
fn engineering_value_parsing_distinguishes_mega_vs_milli() {
    // In schemd labels: uppercase M = Mega (1e6), lowercase m = milli (1e-3).
    assert_eq!(parse_schemd_value(r"1 M\Omega").unwrap().to_spice(), "1Meg");
    assert_eq!(parse_schemd_value(r"10 mH").unwrap().to_spice(), "10m");
    assert_eq!(parse_schemd_value(r"4.7 \mu F").unwrap().to_spice(), "4.7u");
    assert_eq!(parse_schemd_value(r"4k7").unwrap().to_spice(), "4.7k");
    assert_eq!(parse_schemd_value(r"2R2").unwrap().to_spice(), "2.2");
    assert_eq!(
        parse_schemd_value(r"$100\ \mathrm{nF}$")
            .unwrap()
            .to_spice(),
        "100n"
    );
    assert_eq!(parse_schemd_value(r"10 F").unwrap().to_spice(), "10");
    assert_eq!(parse_schemd_value(r"10 fF").unwrap().to_spice(), "10f");
    assert_eq!(parse_schemd_value(r"-12 V").unwrap().to_spice(), "-12");
    assert!(parse_schemd_value("R1").is_none());

    // In SPICE tokens: case-insensitive `m`/`M` = milli, `meg`/`MEG` = mega, `f` = femto.
    assert!((parse_spice_value("10MEG").unwrap().si - 1e7).abs() < 1e-3);
    assert!((parse_spice_value("10M").unwrap().si - 1e-2).abs() < 1e-12);
    assert!((parse_spice_value("10f").unwrap().si - 1e-14).abs() < 1e-24);
    assert_eq!(
        parse_spice_value("4.7u")
            .unwrap()
            .to_schemd_label(UnitKind::Farad),
        "4.7 \\mu F"
    );
    assert_eq!(format_spice_number(1e6), "1Meg");
    assert_eq!(format_spice_number(0.0), "0");
}

#[test]
fn rc_filter_round_trip_preserves_topology_and_values() {
    let src = r#"
source:V1 "5 V" at (100, 120) #blue [type=voltage-dc]
resistor:R1 "10 k\Omega" at (240, 120) #amber
capacitor:C1 "100 nF" at (380, 120) #cyan
ground:G1 at (240, 260) #slate
V1.positive -> R1.in #amber [ortho net=vin]
R1.out -> C1.in #amber [ortho net=vout]
C1.out -> G1.in #slate [ortho]
V1.negative -> G1.in #slate [ortho]
"#;
    let exported = export_source(src, &ExportOptions::default()).unwrap();
    assert!(
        exported.warnings.is_empty(),
        "warnings: {:?}",
        exported.warnings
    );
    assert!(exported.netlist.contains("V1 vin 0 DC 5"));
    assert!(exported.netlist.contains("R1 vin vout 10k"));
    assert!(exported.netlist.contains("C1 vout 0 100n"));
    assert!(exported.netlist.trim_end().ends_with(".end"));

    let imported = import_spice(&exported.netlist, &ImportOptions::default()).unwrap();
    assert!(imported.verified);
    assert!(
        imported.warnings.is_empty(),
        "warnings: {:?}",
        imported.warnings
    );

    // Ensure imported DSL compiles cleanly and passes design-rule audit with zero ShortedSupply.
    let mut compiler = Compiler::default();
    let doc = compiler.compile(&imported.dsl).unwrap();
    let findings = doc.audit();
    assert!(
        findings.is_empty(),
        "unexpected audit findings: {findings:?}\ndsl:\n{}",
        imported.dsl
    );
}

#[test]
fn semiconductors_opamp_and_transformer_export_and_reimport() {
    let src = r#"
source:VIN "AC 1V" at (80, 140) #blue [type=voltage-ac]
transformer:T1 "2:1" at (220, 140) #purple [core=iron dots=same]
diode:D1 "1N5819" at (360, 100) #blue [type=schottky]
transistor:Q1 "2N2222" at (520, 140) #emerald [type=npn]
transistor:M1 "BS170" at (680, 140) #emerald [type=nmos]
amplifier:U1 "OP07" at (840, 140) #blue [type=opamp]
resistor:RL "1 k\Omega" at (1000, 140) #amber
ground:G1 at (520, 320) #slate

VIN.positive -> T1.primary-in #amber [ortho]
VIN.negative -> T1.primary-out #slate [ortho]
T1.primary-out -> G1.in #slate [ortho]
T1.secondary-in -> D1.anode #amber [ortho]
T1.secondary-out -> G1.in #slate [ortho]
D1.cathode -> Q1.base #amber [ortho]
Q1.collector -> M1.gate #amber [ortho]
Q1.emitter -> G1.in #slate [ortho]
M1.drain -> U1.positive #amber [ortho]
M1.source -> G1.in #slate [ortho]
U1.negative -> U1.out #amber [ortho]
U1.out -> RL.in #amber [ortho]
RL.out -> G1.in #slate [ortho]
"#;
    let exported = export_source(
        src,
        &ExportOptions {
            dialect: SpiceDialect::NgSpice,
            include_models: true,
            ..Default::default()
        },
    )
    .unwrap();

    assert!(exported.netlist.contains("L_T1_P "));
    assert!(exported.netlist.contains("L_T1_S "));
    assert!(exported.netlist.contains("K_T1 L_T1_P L_T1_S 0.99"));
    assert!(exported.netlist.contains(".model D_SCHOTTKY"));
    assert!(exported.netlist.contains(".model Q_NPN"));
    assert!(exported.netlist.contains(".model M_NMOS"));
    assert!(exported.netlist.contains(".subckt SCHEMD_OPAMP"));

    let imported = import_spice(&exported.netlist, &ImportOptions::default()).unwrap();
    assert!(imported.verified);
    assert!(imported.dsl.contains("transformer:"));
    assert!(imported.dsl.contains("amplifier:"));
    assert!(imported.dsl.contains("transistor:"));
    assert!(imported.dsl.contains("diode:"));
}

#[test]
fn strict_mode_rejects_non_electrical_and_missing_values() {
    let uml = r#"
class:A "Widget" at (120, 120) #blue
"#;
    let err = export_source(
        uml,
        &ExportOptions {
            strict: true,
            ..Default::default()
        },
    )
    .unwrap_err();
    match err {
        Error::Diagnostics(diags) => {
            assert!(diags.iter().any(|d| d.code == "unsupported-kind"));
        }
        other => panic!("expected diagnostics, got {other:?}"),
    }

    let unlabeled = r#"
resistor:R1 at (120, 120) #amber
ground:G1 at (260, 120) #slate
R1.in -> G1.in #slate [ortho]
R1.out -> G1.in #slate [ortho]
"#;
    let err = export_source(
        unlabeled,
        &ExportOptions {
            strict: true,
            ..Default::default()
        },
    )
    .unwrap_err();
    match err {
        Error::Diagnostics(diags) => {
            assert!(diags.iter().any(|d| d.code == "missing-value"));
        }
        other => panic!("expected missing-value diagnostic, got {other:?}"),
    }
}

#[test]
fn spice_import_handles_continuations_inline_comments_and_subcircuits() {
    let netlist = r#"
* Differential stage with custom IC subcircuit
.subckt MY_ADC in_p in_n clk dout
Rin in_p in_n 100k
.ends MY_ADC

V1 vin 0
+ PULSE(0 3.3 0 1n 1n 5u 10u) ; clock drive
R1 vin n1 4.7k ; series resistor
C1 n1 0 22p
X1 n1 0 vin out_data MY_ADC
Rload out_data 0 10k
.tran 1n 50u
.end
"#;
    let imported = import_spice(netlist, &ImportOptions::default()).unwrap();
    assert!(imported.verified);
    assert!(imported.dsl.contains("ic:X1"));
    assert!(imported.dsl.contains("left=in_p,in_n"));
    assert!(imported.dsl.contains("right=clk,dout"));
    assert!(imported.dsl.contains("4.7 k\\Omega"));
    assert!(imported.dsl.contains("22 pF"));
}

#[test]
fn spice_import_strict_rejects_unsupported_elements() {
    let netlist = r#"
* Behavioral source test
V1 in 0 DC 5
B1 out 0 V=2*V(in)
R1 out 0 1k
.end
"#;
    let err = import_spice(
        netlist,
        &ImportOptions {
            strict: true,
            ..Default::default()
        },
    )
    .unwrap_err();
    match err {
        Error::Diagnostics(diags) => {
            assert!(diags.iter().any(|d| d.code == "unsupported-element"));
        }
        other => panic!("expected unsupported-element diagnostic, got {other:?}"),
    }
}

#[test]
fn power_rail_meters_switches_and_controlled_sources_export() {
    let src = r#"
power:VCC "5 V" at (80, 120) #blue [type=vcc]
switch:SW1 at (220, 120) #slate [type=spst-closed]
meter:AM1 at (360, 120) #blue [type=ammeter]
resistor:R1 "100 \Omega" at (520, 120) #amber
meter:VM1 at (520, 220) #blue [type=voltmeter]
ground:G1 at (660, 280) #slate
VCC.in -> SW1.in #blue [ortho]
SW1.out -> AM1.in #amber [ortho]
AM1.out -> R1.in #amber [ortho]
AM1.out -> VM1.in #amber [ortho]
R1.out -> G1.in #slate [ortho]
VM1.out -> G1.in #slate [ortho]
"#;
    let exported = export_source(src, &ExportOptions::default()).unwrap();
    assert!(exported.netlist.contains("VCC 5_V 0 DC 5"));
    assert!(exported.netlist.contains("1m ; closed switch SW1"));
    assert!(exported.netlist.contains("DC 0 ; ammeter AM1"));
    assert!(exported.netlist.contains("1G ; voltmeter VM1"));
}

#[test]
fn negative_coupling_imports_as_opposite_dots_transformer() {
    let netlist = r#"
* Flyback transformer
V1 p1 0 DC 12
L1 p1 0 1m
L2 s1 0 250u
K1 L1 L2 -0.95
Rload s1 0 100
.end
"#;
    let imported = import_spice(netlist, &ImportOptions::default()).unwrap();
    assert!(imported.verified);
    assert!(imported.dsl.contains("transformer:K1 \"2:1\""));
    assert!(imported.dsl.contains("dots=opposite"));
    assert!(imported.dsl.contains("core=iron"));
}

#[cfg(feature = "cli")]
#[test]
fn cli_export_and_import_round_trip_via_stdio() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let bin = env!("CARGO_BIN_EXE_schemd-spice");
    let src = r#"
source:V1 "5 V" at (100, 120) #blue [type=voltage-dc]
resistor:R1 "1 k\Omega" at (240, 120) #amber
ground:G1 at (240, 240) #slate
V1.positive -> R1.in #amber [ortho]
R1.out -> G1.in #slate [ortho]
V1.negative -> G1.in #slate [ortho]
"#;

    let mut child = Command::new(bin)
        .args(["export", "--strict"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(src.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "export failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let spice = String::from_utf8(out.stdout).unwrap();
    assert!(spice.contains("R1 "));

    let mut child2 = Command::new(bin)
        .args(["import", "--strict"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child2
        .stdin
        .take()
        .unwrap()
        .write_all(spice.as_bytes())
        .unwrap();
    let out2 = child2.wait_with_output().unwrap();
    assert!(
        out2.status.success(),
        "import failed: {}",
        String::from_utf8_lossy(&out2.stderr)
    );
    let dsl = String::from_utf8(out2.stdout).unwrap();
    assert!(dsl.contains("resistor:R1"));
}

/// Import in normal mode, and check that strict mode fails with the same
/// losses as errors. Returns the output and the `(code, line)` of each loss.
#[track_caller]
fn import_losses(netlist: &str) -> (ImportOutput, Vec<(&'static str, usize)>) {
    let output = import_spice(netlist, &ImportOptions::default()).unwrap();
    assert!(output.verified);
    let losses: Vec<_> = output
        .warnings
        .iter()
        .filter(|w| w.code != "inlined-parameter")
        .map(|w| (w.code, w.line))
        .collect();
    let strict = import_spice(
        netlist,
        &ImportOptions {
            strict: true,
            ..Default::default()
        },
    );
    let errors = match strict {
        Ok(_) => Vec::new(),
        Err(Error::Diagnostics(errors)) => errors,
        Err(other) => panic!("expected diagnostics, got {other:?}"),
    };
    assert!(errors.iter().all(|e| e.severity == Severity::Error));
    let codes: Vec<_> = errors.iter().map(|e| (e.code, e.line)).collect();
    assert_eq!(codes, losses, "strict mode reports other losses");
    (output, losses)
}

const LOSSY_DECK: &str = "V1 in 0 SIN(0 1 1k)
R1 in out {RV}
C1 out 0 100n IC=2
.param RV=1k
.tran 1u 5m
.ic V(out)=2
.end
";

#[test]
fn import_reports_every_loss_with_its_line() {
    let (output, losses) = import_losses(LOSSY_DECK);
    assert_eq!(
        losses,
        [
            ("missing-title", 1),
            ("lossy-waveform", 1),
            ("dropped-parameter", 3),
            ("ignored-directive", 6),
        ]
    );
    let text: Vec<String> = output.warnings.iter().map(ToString::to_string).collect();
    assert!(text[1].contains("SIN(0 1 1k)") && text[1].contains("frequency"));
    assert!(text[2].contains("IC=2") && text[2].contains("initial condition"));
    assert!(text[3].starts_with("warning[inlined-parameter] line 4:"));
    assert!(text[4].contains(".ic V(out)=2"));
    assert!(output.dsl.contains(r#"resistor:R1 "1 k\Omega""#));
}

#[test]
fn numeric_parameters_are_resolved_in_strict_mode() {
    let netlist = "* Parameters
.param rv = 1k, CV={100n}
V1 in 0 PULSE(0 {vh} 0 1n 1n 5u 10u)
R1 in out {RV}
R2 out 0 '2k'
C1 out 0 'cv'
.param VH=3.3
.end
";
    let output = import_spice(
        netlist,
        &ImportOptions {
            strict: true,
            ..Default::default()
        },
    )
    .unwrap();
    for label in [
        r"1 k\Omega",
        r"2 k\Omega",
        "100 nF",
        "PULSE(0 3.3 0 1n 1n 5u 10u)",
    ] {
        assert!(output.dsl.contains(&format!("\"{label}\"")), "{label}");
    }
    let codes: Vec<_> = output.warnings.iter().map(|w| (w.code, w.line)).collect();
    assert_eq!(
        codes,
        [
            ("inlined-parameter", 2),
            ("inlined-parameter", 2),
            ("inlined-parameter", 7),
        ]
    );
}

#[test]
fn unresolved_parameters_and_values_are_reported() {
    let (output, losses) = import_losses(
        "* Parameters
.param A=1k B={2*A}
.param C=1k
.param C=2k
R1 in 0 {B}
R2 in 0 {2 * A}
R3 in 0 {C}
R4 in 0 2*A
R5 in 0 4k7
V1 in 0 PWL(0 0 1m {VH})
.subckt PART a b
.param A=5
.ic V(a)=1
.ends
.end
",
    );
    let value = "unresolved-value";
    let parameter = "unresolved-parameter";
    assert_eq!(
        losses,
        [
            (parameter, 2),
            (parameter, 4),
            (value, 5),
            (value, 6),
            (value, 7),
            (value, 8),
            (value, 9),
            (value, 10),
        ]
    );
    // The text stays whole; no digits are taken from an expression.
    for label in ["{B}", "{2 * A}", "{C}", "2*A", "4k7"] {
        assert!(output.dsl.contains(&format!("\"{label}\"")), "{label}");
    }
}

#[test]
fn directives_are_reported_only_when_they_change_the_circuit() {
    for directive in [
        ".ic V(a)=1",
        ".nodeset V(a)=1",
        ".include parts.lib",
        ".inc parts.lib",
        ".lib parts.lib TT",
        ".global vdd",
        ".func f(x) {x*2}",
    ] {
        let (output, losses) = import_losses(&format!("* T\nR1 a 0 1k\n{directive}\n.end\n"));
        assert_eq!(losses, [("ignored-directive", 3)], "{directive}");
        assert!(output.warnings[0].message.contains(directive));
    }
    for directive in [
        ".op",
        ".tran 1u 1m",
        ".ac dec 10 1 1meg",
        ".print tran v(a)",
        ".meas tran x max v(a)",
        ".options reltol=1e-4",
        ".backanno",
    ] {
        let (_, losses) = import_losses(&format!("* T\nR1 a 0 1k\n{directive}\n.end\n"));
        assert!(losses.is_empty(), "{directive}: {losses:?}");
    }
}

#[test]
fn source_cards_keep_one_value_and_report_the_rest() {
    let lossy = "lossy-waveform";
    let dropped = "dropped-parameter";
    for (spec, label, kind, expected) in [
        ("5", "5 V", "voltage-dc", vec![]),
        ("DC 5", "5 V", "voltage-dc", vec![]),
        ("AC 2", "2 V", "voltage-ac", vec![]),
        ("DC 5 AC 1", "5 V", "voltage-dc", vec![dropped]),
        ("DC 0 SIN(0 1 1k)", "0 V", "voltage-dc", vec![dropped]),
        ("AC 1 45", "1 V", "voltage-ac", vec![dropped]),
        ("SIN(1 2 1k)", "2 V", "voltage-ac", vec![lossy]),
        ("sin ( 1 2 1k )", "2 V", "voltage-ac", vec![lossy]),
        ("SINE 1 2 1k", "2 V", "voltage-ac", vec![lossy]),
        (
            "SIN(1, 2, 1k) AC 1",
            "2 V",
            "voltage-ac",
            vec![lossy, dropped],
        ),
        ("PWL(0 0 1m 5)", "PWL(0 0 1m 5)", "voltage-dc", vec![]),
    ] {
        let (output, losses) = import_losses(&format!("* T\nV1 a 0 {spec}\nR1 a 0 1k\n.end\n"));
        let codes: Vec<_> = losses.iter().map(|l| l.0).collect();
        assert_eq!(codes, expected, "{spec}");
        let part = format!("source:V1 \"{label}\" #blue [type={kind}]");
        assert!(output.dsl.contains(&part), "{spec}:\n{}", output.dsl);
    }
    let (output, losses) = import_losses("* T\nI1 a 0 PULSE(0 1m 0 1n 1n 5u 10u)\nR1 a 0 1k\n");
    assert!(losses.is_empty());
    assert!(output.dsl.contains("\"PULSE(0 1m 0 1n 1n 5u 10u)\""));
}

#[test]
fn device_settings_are_reported() {
    for card in [
        "R9 a 0 1k TC=0.01",
        "C9 a 0 1u IC = 2",
        "L9 a 0 1m IC=1m",
        "D9 a 0 1N4148 2",
        "Q9 a a 0 2N2222 2",
        "Q9 a a 0 2N2222 OFF",
        "M9 a a 0 0 NM W=10u L=1u",
        "J9 a a 0 JN 2",
        "E9 a 0 a 0 2 MAX=5",
        "X9 a 0 PART R=1k",
        "X9 a 0 PART PARAMS: R=1k",
    ] {
        let (output, losses) = import_losses(&format!("* T\nR1 a 0 1k\n{card}\n.end\n"));
        assert_eq!(losses, [("dropped-parameter", 3)], "{card}");
        assert!(!output.dsl.contains("PARAMS"), "{card}");
    }
    for (card, code) in [
        ("Q9 a a 0 sub 2N2222", "ignored-substrate"),
        ("M9 a a 0 sub NM", "ignored-bulk"),
        ("E9 a 0 POLY(1) a 0 0 2", "unsupported-element"),
        ("G9 a 0 a 0 {gm}", "unresolved-value"),
    ] {
        let (_, losses) = import_losses(&format!("* T\nR1 a 0 1k\n{card}\n.end\n"));
        assert_eq!(losses, [(code, 3)], "{card}");
    }
}

#[test]
fn transformer_import_keeps_the_ratio_and_reports_other_values() {
    let deck = |l1: &str, l2: &str, k: &str| {
        format!("* T\nV1 a 0 AC 1\nL1 a 0 {l1}\nL2 b 0 {l2}\nK1 L1 L2 {k}\nR1 b 0 1k\n.end\n")
    };
    for (l1, l2, k, ratio, lossy) in [
        ("1m", "250u", "0.99", "2:1", false),
        ("1m", "9m", "-0.85", "1:3", false),
        ("1m", "10u", "0.99", "10:1", false),
        ("1m", "160u", "0.99", "2.5:1", false),
        ("100m", "1m", "0.99", "10:1", true),
        ("1m", "250u", "0.5", "2:1", true),
    ] {
        let (output, losses) = import_losses(&deck(l1, l2, k));
        assert!(
            output.dsl.contains(&format!("transformer:K1 \"{ratio}\"")),
            "{l1} {l2}:\n{}",
            output.dsl
        );
        let expected: &[_] = if lossy {
            &[("lossy-transformer", 5)]
        } else {
            &[]
        };
        assert_eq!(losses, expected, "{l1} {l2} {k}");
    }
    let (_, losses) = import_losses(&deck("1m", "1m", "{K}"));
    assert_eq!(losses, [("unresolved-value", 5)]);
}

#[test]
fn numbers_keep_their_spice_meaning() {
    let (output, losses) = import_losses(
        "* T
R1 a 0 10M $ milliohms
C1 a 0 10\u{b5}
G1 a 0 a 0 10M ; millisiemens
E1 a 0 a 0 2
.end
",
    );
    assert!(losses.is_empty(), "{losses:?}");
    for part in [
        r#"R1 "10 m\Omega""#,
        r#"C1 "10 \mu F""#,
        r#"G1 "10 m""#,
        r#"E1 "2""#,
    ] {
        assert!(output.dsl.contains(part), "{part}:\n{}", output.dsl);
    }
}

#[test]
fn strict_import_accepts_the_decks_that_export_writes() {
    let src = r#"
source:V1 "PULSE(0 5 0 1n 1n 5u 10u)" at (80, 140) #blue [type=voltage-pulse]
transformer:T1 "3:1" at (220, 140) #purple [core=air dots=opposite]
diode:D1 at (360, 100) #blue [type=schottky]
transistor:M1 at (520, 140) #emerald [type=nmos]
amplifier:U1 at (680, 140) #blue [type=opamp]
switch:S1 at (840, 140) #slate [type=spst-closed]
resistor:R1 "1 k\Omega" at (1000, 140) #amber
ground:G1 at (520, 320) #slate
V1.positive -> T1.primary-in #amber [ortho]
V1.negative -> G1.in #slate [ortho]
T1.primary-out -> G1.in #slate [ortho]
T1.secondary-in -> D1.anode #amber [ortho]
T1.secondary-out -> G1.in #slate [ortho]
D1.cathode -> M1.gate #amber [ortho]
M1.drain -> U1.positive #amber [ortho]
M1.source -> G1.in #slate [ortho]
U1.negative -> U1.out #amber [ortho]
U1.out -> S1.in #amber [ortho]
S1.out -> R1.in #amber [ortho]
R1.out -> G1.in #slate [ortho]
"#;
    let exported = export_source(src, &ExportOptions::default()).unwrap();
    let (_, losses) = import_losses(&exported.netlist);
    assert!(losses.is_empty(), "{losses:?}\n{}", exported.netlist);
}

#[test]
fn export_reports_units_that_do_not_fit_the_part() {
    let export = |part: &str, strict: bool| {
        // The options come last on the line, after the position and color.
        let (head, options) = part.split_once(" [").unwrap_or((part, ""));
        let options = options.trim_end_matches(']');
        let source = format!("{head} at (120, 120) #amber [{options}]\n").replace(" []", "");
        export_source(
            &source,
            &ExportOptions {
                strict,
                ..Default::default()
            },
        )
    };
    let has_mismatch =
        |diags: &[schemd_spice::Diagnostic]| diags.iter().any(|d| d.code == "unit-mismatch");
    // The open pins are errors in strict mode too, so look for the code.
    for (part, wrong) in [
        (r#"resistor:X1 "2.2 V""#, true),
        (r#"resistor:X1 "10 kHz""#, true),
        (r#"resistor:X1 "10 \mu F""#, true),
        (r#"resistor:X1 "10 k\Omega""#, false),
        (r#"resistor:X1 "10\,\text{k}\ohm""#, false),
        (r#"resistor:X1 "10 Mohm""#, false),
        (r#"resistor:X1 "10 k""#, false),
        (r#"resistor:X1 "4k7""#, false),
        (r#"resistor:X1 "2R2""#, false),
        (r#"capacitor:X1 "10 \Omega""#, true),
        (r#"capacitor:X1 "2R2""#, true),
        (r#"capacitor:X1 "4.7 \mu F""#, false),
        (r#"capacitor:X1 "10 fF""#, false),
        (r#"capacitor:X1 "10 f""#, false),
        (r#"inductor:X1 "10 turns""#, true),
        (r#"inductor:X1 "10\,\mu\text{H}""#, false),
        (r#"source:X1 "5 A" [type=voltage-dc]"#, true),
        (r#"source:X1 "AC 5 A" [type=voltage-ac]"#, true),
        (r#"source:X1 "AC 1V" [type=voltage-ac]"#, false),
        (r#"source:X1 "SIN(0 1 1k)" [type=voltage-ac]"#, false),
        (r#"source:X1 "5 A" [type=voltage-pulse]"#, true),
        (r#"source:X1 "5 mA" [type=current-dc]"#, false),
        (r#"source:X1 "5 V" [type=current-dc]"#, true),
        (r#"source:X1 "2 V" [type=vcvs]"#, true),
        (r#"source:X1 "2 mS" [type=vccs]"#, false),
        (r#"source:X1 "2 \Omega" [type=ccvs]"#, false),
        (r#"load:X1 "60 W" [type=lamp]"#, true),
        (r#"load:X1 "8 \Omega" [type=speaker]"#, false),
    ] {
        let output = export(part, false).unwrap();
        assert_eq!(has_mismatch(&output.warnings), wrong, "{part}");
        match export(part, true) {
            Err(Error::Diagnostics(errors)) => {
                assert_eq!(has_mismatch(&errors), wrong, "{part} in strict mode");
            }
            other => panic!("{part}: expected open pins, got {other:?}"),
        }
    }
    let output = export(r#"resistor:X1 "2.2 V""#, false).unwrap();
    let warning = output
        .warnings
        .iter()
        .find(|w| w.code == "unit-mismatch")
        .unwrap();
    assert_eq!(warning.line, 1);
    assert!(warning.message.contains("2.2 V"));
}

#[cfg(feature = "cli")]
#[test]
fn cli_strict_import_fails_on_a_lossy_deck() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    for (args, success) in [(&["import"][..], true), (&["import", "--strict"], false)] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_schemd-spice"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(LOSSY_DECK.as_bytes()).unwrap();
        drop(stdin);
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.success(), success, "{args:?}");
        assert_eq!(out.stdout.is_empty(), !success, "{args:?}");
        let stderr = String::from_utf8(out.stderr).unwrap();
        for loss in [
            "[lossy-waveform] line 1",
            "[dropped-parameter] line 3",
            "[ignored-directive] line 6",
        ] {
            assert!(stderr.contains(loss), "{args:?}: {stderr}");
        }
    }
}

/// A deck of three parts below the given first line.
fn deck_with_first_line(line: &str) -> String {
    format!("{line}\nV1 in 0 5\nR1 in 5 1k\nR2 5 0 10k\n.end\n")
}

#[test]
fn first_line_is_the_title_even_with_the_letter_of_an_element() {
    for title in [
        "Rectifier with load bank",
        "RC low-pass filter",
        "Low pass filter 10k",
        "Voltage divider",
        "Voltage divider 5 V",
        "Diode clamp circuit test",
        "Common emitter amplifier 2",
        "Inverting amplifier with gain 10",
        "Regulator 5 V",
        "Resistor network 5 10",
        "Mirror of two matched current sources",
        "Example",
        "2N3904 amplifier; second try",
    ] {
        let (output, losses) = import_losses(&deck_with_first_line(title));
        assert!(losses.is_empty(), "{title}: {losses:?}");
        assert_eq!(output.ast.components.len(), 4, "{title}:\n{}", output.dsl);
        assert_eq!(output.ast.title, title);
    }
}

#[test]
fn connected_part_on_the_first_line_is_kept_and_reported() {
    for (line, reference) in [
        ("R9 in 0 1k", "R9"),
        ("R9 in open 1k", "R9"),
        ("Rload 5 0 {RL}", "Rload"),
        ("Vaux in GND", "Vaux"),
        ("Vin in 0 SIN(0 1 1k)", "Vin"),
        ("D1 in 5 DX", "D1"),
        ("E1 in 0 5 0 10", "E1"),
        ("X1 in 5 AMP G=2", "X1"),
    ] {
        let (output, losses) = import_losses(&deck_with_first_line(line));
        assert!(losses.contains(&("missing-title", 1)), "{line}: {losses:?}");
        assert!(output.dsl.contains(&format!(":{reference} ")), "{line}");
        // With a title above it, the same card is not reported for its place.
        let (_, losses) = import_losses(&deck_with_first_line(&format!("*\n{line}")));
        assert!(losses.iter().all(|l| l.0 != "missing-title"), "{line}");
    }
    // A continuation line belongs to the part.
    let (output, _) = import_losses("Q1 c b\n+ 0 QN\nR1 c 0 1k\nR2 b 0 1k\n.model QN NPN\n.end\n");
    assert!(output.dsl.contains("transistor:Q1"));
    // The only part of a deck has no other card to connect to.
    let (output, _) = import_losses("R1 a b 1k\n");
    assert!(output.dsl.contains("resistor:R1"));
}

#[test]
fn title_that_could_be_a_part_is_reported() {
    let output = import_spice(
        &deck_with_first_line("R9 a b 1k"),
        &ImportOptions {
            strict: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(output.ast.title, "R9 a b 1k");
    let codes: Vec<_> = output.warnings.iter().map(|w| (w.code, w.line)).collect();
    assert_eq!(codes, [("title-like-part", 1)]);
}

#[test]
fn control_blocks_are_skipped() {
    let deck = "* T
V1 in 0 5
.CONTROL
run
* a comment
let r = 2
plot v(in) v(out)
+ v(mid)
alter r1 = 2k
.param RV=9k
.include other.cir
print all
.endc
R1 in out {RV}
.param RV=1k
.control
quit
.endc
C1 out 0 1u
.end
run
";
    let (output, losses) = import_losses(deck);
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(output.ast.components.len(), 4, "{}", output.dsl);
    assert!(output.dsl.contains(r#"resistor:R1 "1 k\Omega""#));
    let codes: Vec<_> = output.warnings.iter().map(|w| (w.code, w.line)).collect();
    assert_eq!(codes, [("inlined-parameter", 15)]);
}

#[test]
fn control_block_without_an_end_is_an_error() {
    for end in ["", ".end\n"] {
        let deck = format!("* T\nV1 in 0 5\n.control\nrun\nR1 in 0 1k\n{end}");
        let Err(Error::Diagnostics(errors)) = import_spice(&deck, &ImportOptions::default()) else {
            panic!("expected diagnostics");
        };
        let codes: Vec<_> = errors.iter().map(|e| (e.code, e.line)).collect();
        assert_eq!(codes, [("unterminated-control", 3)]);
    }
}

#[test]
fn behavioral_controlled_sources_with_few_tokens_are_reported_as_unsupported() {
    for card in [
        "E9 out 0 VALUE={2*V(in)}",
        "G9 out 0 VALUE = {V(in)/1k}",
        "E9 out 0 TABLE {V(in)} (0,0) (1,1)",
        "E9 out 0 LAPLACE {V(in)} {1/(1+s)}",
    ] {
        let deck = format!("* T\nV1 in 0 5\nR1 in 0 1k\n{card}\n.end\n");
        let (_, losses) = import_losses(&deck);
        assert_eq!(losses, [("unsupported-element", 4)], "{card}");
    }
}

#[test]
fn param_overridden_by_expression_or_missing_name_is_not_inlined() {
    let deck = "* Params
.param RV=1k
.param RV={2*1k}
.param A={2*1k}
.param A=1k
.param =1k
R1 in 0 {RV}
R2 in 0 {A}
R3 in 0 {}
.end
";
    let (output, losses) = import_losses(deck);
    assert_eq!(
        losses,
        [
            ("unresolved-parameter", 3),
            ("unresolved-parameter", 4),
            ("unresolved-parameter", 5),
            ("unresolved-parameter", 6),
            ("unresolved-value", 7),
            ("unresolved-value", 8),
            ("unresolved-value", 9),
        ]
    );
    assert!(
        output
            .warnings
            .iter()
            .all(|w| w.code != "inlined-parameter"),
        "invalidated params must not emit inlined-parameter: {:?}",
        output.warnings
    );
    assert!(output.dsl.contains("\"{RV}\""));
    assert!(output.dsl.contains("\"{A}\""));
}

#[test]
fn mosfet_bulk_zero_and_gnd_are_treated_as_the_same_node() {
    let deck = "* Bulk tied to reference node under alternate spellings
V1 d 0 5
R1 d g 10k
M1 d g 0 gnd NM
M2 d g GND 0 NM
.model NM NMOS
.end
";
    let (_, losses) = import_losses(deck);
    assert!(losses.is_empty(), "{losses:?}");
}

#[test]
fn bjt_area_parameter_expression_is_not_mistaken_for_substrate() {
    let deck = "* BJT with area expression
R1 c 0 1k
Q1 c b 0 2N2222 {AREA}
.end
";
    let (output, losses) = import_losses(deck);
    assert_eq!(losses, [("dropped-parameter", 3)]);
    assert!(output.dsl.contains("\"2N2222\""));
}

#[test]
fn subckt_models_and_nodes_do_not_leak_to_top_level() {
    let deck = "Low pass filter 10k
.subckt MY_AMP pass filter out
.model Q1 PNP
R1 pass filter 1k
.ends
V1 in 0 5
Q1 in in 0 Q1
X1 in 0 out MY_AMP
.model Q1 NPN
.end
";
    let (output, losses) = import_losses(deck);
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(output.ast.title, "Low pass filter 10k");
    assert!(output.dsl.contains("[type=npn]"), "{}", output.dsl);

    // Non-SPICE-element numbered words on line 1 do not trigger title-like-part.
    for title in ["P1 power supply", "A1 lab report"] {
        let out = import_spice(
            &deck_with_first_line(title),
            &ImportOptions {
                strict: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(out.ast.title, title);
        assert!(out.warnings.is_empty(), "{title}: {:?}", out.warnings);
    }
}

#[test]
fn export_normalizes_dc_ac_source_labels_and_sanitizes_waveforms() {
    let src = r#"
source:V1 "AC 1 V" at (80, 120) #blue [type=voltage-ac]
source:V2 "DC 5 mV" at (80, 220) #blue [type=voltage-dc]
source:V3 "DC 1 MV" at (80, 320) #blue [type=voltage-dc]
source:I1 "DC 10 \mu A" at (80, 420) #blue [type=current-dc]
source:I2 "5 Aac" at (80, 520) #blue [type=current-ac]
source:V4 "PULSE (0 5 0 1n 1n 5u 10u)" at (80, 620) #blue [type=voltage-pulse]
source:V5 "AC 1 45" at (80, 720) #blue [type=voltage-ac]
resistor:R1 "1 k\Omega" at (300, 120) #amber
ground:G1 at (300, 720) #slate
V1.positive -> R1.in #amber [ortho]
V1.negative -> G1.in #slate [ortho]
V2.positive -> R1.in #amber [ortho]
V2.negative -> G1.in #slate [ortho]
V3.positive -> R1.in #amber [ortho]
V3.negative -> G1.in #slate [ortho]
I1.positive -> R1.in #amber [ortho]
I1.negative -> G1.in #slate [ortho]
I2.positive -> R1.in #amber [ortho]
I2.negative -> G1.in #slate [ortho]
V4.positive -> R1.in #amber [ortho]
V4.negative -> G1.in #slate [ortho]
V5.positive -> R1.in #amber [ortho]
V5.negative -> G1.in #slate [ortho]
R1.out -> G1.in #slate [ortho]
"#;
    let exported = export_source(
        src,
        &ExportOptions {
            strict: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(exported.netlist.contains("V1 N001 0 AC 1\n"));
    assert!(exported.netlist.contains("V2 N001 0 DC 5m\n"));
    assert!(exported.netlist.contains("V3 N001 0 DC 1Meg\n"));
    assert!(exported.netlist.contains("I1 N001 0 DC 10u\n"));
    assert!(exported.netlist.contains("I2 N001 0 AC 5\n"));
    assert!(
        exported
            .netlist
            .contains("V4 N001 0 PULSE (0 5 0 1n 1n 5u 10u)\n")
    );
    assert!(exported.netlist.contains("V5 N001 0 AC 1 45\n"));

    // Pulse source with wrong-unit DC label reports unit-mismatch in strict mode.
    let bad_pulse = r#"
source:V1 "DC 5 A" at (80, 120) #blue [type=voltage-pulse]
ground:G1 at (200, 120) #slate
V1.positive -> G1.in #slate [ortho]
V1.negative -> G1.in #slate [ortho]
"#;
    let Err(Error::Diagnostics(diags)) = export_source(
        bad_pulse,
        &ExportOptions {
            strict: true,
            ..Default::default()
        },
    ) else {
        panic!("expected unit-mismatch error");
    };
    assert!(diags.iter().any(|d| d.code == "unit-mismatch"));
}

#[test]
fn extreme_numbers_do_not_overflow_or_saturate() {
    assert!(parse_spice_value("1e308k").is_none());
    assert!(parse_schemd_value(r"1e308 k\Omega").is_none());
    assert_eq!(format_spice_number(1e30), "1e30");
}

#[test]
fn directed_references_leave_exported_spice_netlist_unchanged() {
    let base = r#"
source:V1 "5 V" at (80, 120) #blue [type=voltage-dc]
resistor:R1 "1 k\Omega" at (240, 120) #amber
ground:G1 at (400, 120) #slate
V1.positive -> R1.in #blue [ortho]
R1.out -> G1.in #slate [ortho]
V1.negative -> G1.in #slate [ortho]
"#;
    let annotated = format!(
        "{base}voltage \"V_R\" across R1.in -> R1.out [side=top]\nvoltage \"V_S\" across V1.negative -> V1.positive [style=signs]\ncurrent \"I\" along V1.positive -> R1.in [pos=mid]\n"
    );
    let opts = ExportOptions {
        strict: true,
        ..Default::default()
    };
    let a = export_source(base, &opts).unwrap();
    let b = export_source(&annotated, &opts).unwrap();
    assert_eq!(a.netlist, b.netlist);
    assert_eq!(a.node_map, b.node_map);
}

#[test]
fn colliding_hierarchical_ids_respect_reserved_suffixes() {
    let source = "* hierarchy
Rfoo_1_2 a b 1k
Rfoo.1 b c 2k
Rfoo/1 c d 3k
Rfoo_1_4 d e 4k
Rfoo:1 e f 5k
Rfoo_1_3 f g 6k
.end";
    let result = import_spice(source, &ImportOptions::default()).unwrap();
    assert!(result.verified);
    let ids: Vec<_> = result
        .ast
        .components
        .iter()
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "Rfoo_1_2",
            "Rfoo_1",
            "Rfoo_1_3",
            "Rfoo_1_4",
            "Rfoo_1_5",
            "Rfoo_1_3_2"
        ]
    );
}
