use schemd_core::Compiler;
use schemd_spice::value::{UnitKind, format_spice_number, parse_schemd_value, parse_spice_value};
use schemd_spice::{
    Error, ExportOptions, ImportOptions, SpiceDialect, export_source, import_spice,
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
