use schemd_core::Compiler;
use schemd_kicad::{
    Error, ImportOptions, LayoutMode, Standard, export_kicad_netlist, import_kicad_sch, sexp,
};

const RC_KICAD_SCH: &str = r##"(kicad_sch (version 20231120) (generator "eeschema")
  (title_block
    (title "RC Low-Pass Filter")
  )
  (lib_symbols
    (symbol "Device:R"
      (symbol "R_1_1"
        (pin passive line (at 0 3.81 270) (length 1.27) (name "~") (number "1"))
        (pin passive line (at 0 -3.81 90) (length 1.27) (name "~") (number "2"))
      )
    )
    (symbol "Device:C"
      (symbol "C_1_1"
        (pin passive line (at 0 3.81 270) (length 2.794) (name "~") (number "1"))
        (pin passive line (at 0 -3.81 90) (length 2.794) (name "~") (number "2"))
      )
    )
    (symbol "power:GND" (power)
      (symbol "GND_1_1"
        (pin power_in line (at 0 0 90) (length 0) (name "GND") (number "1"))
      )
    )
    (symbol "power:+5V" (power)
      (symbol "+5V_1_1"
        (pin power_in line (at 0 0 90) (length 0) (name "+5V") (number "1"))
      )
    )
  )

  (symbol (lib_id "power:+5V") (at 50 50 0) (unit 1)
    (property "Reference" "#PWR01")
    (property "Value" "+5V")
  )
  (symbol (lib_id "Device:R") (at 70 50 90) (unit 1)
    (property "Reference" "R1")
    (property "Value" "10k")
  )
  (symbol (lib_id "Device:C") (at 90 65 0) (unit 1)
    (property "Reference" "C1")
    (property "Value" "100nF")
  )
  (symbol (lib_id "power:GND") (at 90 80 0) (unit 1)
    (property "Reference" "#PWR02")
    (property "Value" "GND")
  )

  (wire (pts (xy 50 50) (xy 66.19 50)))
  (wire (pts (xy 73.81 50) (xy 90 50)))
  (wire (pts (xy 90 50) (xy 90 61.19)))
  (label "VOUT" (at 85 50 0))
  (wire (pts (xy 90 68.81) (xy 90 80)))
)"##;

#[test]
fn sexp_parser_handles_escapes_and_rejects_malformed_input() {
    let parsed = sexp::parse(r#"(kicad_sch (title "A \"quoted\" \\ path\nline"))"#).unwrap();
    assert_eq!(parsed.tag(), Some("kicad_sch"));
    assert_eq!(
        parsed.find("title").and_then(|t| t.str_at(1)),
        Some("A \"quoted\" \\ path\nline")
    );
    assert!(sexp::parse("(unclosed (list)").is_err());
    assert!(sexp::parse("(ok) trailing").is_err());
}

#[test]
fn import_rc_kicad_schematic_preserves_layout_and_verifies_topology() {
    let imported = import_kicad_sch(RC_KICAD_SCH, &ImportOptions::default()).unwrap();
    assert!(imported.verified);
    assert!(
        imported.warnings.is_empty(),
        "warnings: {:?}",
        imported.warnings
    );
    assert!(imported.dsl.contains("resistor:R1 \"10k\""));
    assert!(imported.dsl.contains("capacitor:C1 \"100nF\""));
    assert!(imported.dsl.contains("ground:GND"));
    assert!(imported.dsl.contains("power:"));
    assert!(imported.dsl.contains("net=VOUT"));
    assert_eq!(imported.ast.title, "RC Low-Pass Filter");

    let auto = import_kicad_sch(
        RC_KICAD_SCH,
        &ImportOptions {
            layout: LayoutMode::Auto,
            standard: Standard::Iec,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(auto.verified);
    assert_eq!(auto.ast.standard, Standard::Iec);
}

#[test]
fn crossing_wires_without_junction_stay_isolated_while_junctions_connect() {
    let base = |junction_line: &str| {
        format!(
            r#"(kicad_sch (version 20231120)
  (lib_symbols
    (symbol "Device:R"
      (symbol "R_1_1"
        (pin passive line (at 0 3.81 270) (length 1.27) (name "~") (number "1"))
        (pin passive line (at 0 -3.81 90) (length 1.27) (name "~") (number "2"))
      )
    )
  )
  (symbol (lib_id "Device:R") (at 80 100 90) (unit 1) (property "Reference" "R1") (property "Value" "1k"))
  (symbol (lib_id "Device:R") (at 120 100 90) (unit 1) (property "Reference" "R2") (property "Value" "2k"))
  (symbol (lib_id "Device:R") (at 100 80 0) (unit 1) (property "Reference" "R3") (property "Value" "3k"))
  (symbol (lib_id "Device:R") (at 100 120 0) (unit 1) (property "Reference" "R4") (property "Value" "4k"))

  (wire (pts (xy 83.81 100) (xy 116.19 100)))
  (wire (pts (xy 100 83.81) (xy 100 116.19)))
  {junction_line}
)"#
        )
    };

    let mut compiler = Compiler::default();

    let no_junc = import_kicad_sch(&base(""), &ImportOptions::default()).unwrap();
    assert!(no_junc.verified);
    let doc_a = compiler.compile(&no_junc.dsl).unwrap();
    assert_eq!(
        doc_a.nets().len(),
        2,
        "crossing wires without junction must stay separate"
    );

    let with_junc = import_kicad_sch(
        &base("(junction (at 100 100) (diameter 0))"),
        &ImportOptions::default(),
    )
    .unwrap();
    assert!(with_junc.verified);
    let doc_b = compiler.compile(&with_junc.dsl).unwrap();
    assert_eq!(
        doc_b.nets().len(),
        1,
        "explicit junction must merge crossing wires"
    );
}

#[test]
fn extends_inheritance_mirrored_transistor_and_custom_ic_fallback() {
    let sch = r##"(kicad_sch (version 20231120)
  (lib_symbols
    (symbol "Device:R"
      (symbol "R_1_1"
        (pin passive line (at 0 3.81 270) (length 1.27) (name "~") (number "1"))
        (pin passive line (at 0 -3.81 90) (length 1.27) (name "~") (number "2"))
      )
    )
    (symbol "Device:R_US"
      (extends "R")
    )
    (symbol "Device:Q_NPN_BCE"
      (symbol "Q_NPN_BCE_1_1"
        (pin input line (at -5.08 0 0) (length 2.54) (name "B") (number "1"))
        (pin passive line (at 2.54 5.08 270) (length 2.54) (name "C") (number "2"))
        (pin passive line (at 2.54 -5.08 90) (length 2.54) (name "E") (number "3"))
      )
    )
    (symbol "MCU_Custom:SensorChip"
      (symbol "SensorChip_1_1"
        (pin input line (at -7.62 2.54 0) (length 2.54) (name "SDA") (number "1"))
        (pin input line (at -7.62 -2.54 0) (length 2.54) (name "SCL") (number "2"))
        (pin output line (at 7.62 0 180) (length 2.54) (name "INT") (number "3"))
        (pin power_in line (at 0 -5.08 90) (length 2.54) (name "GND") (number "4"))
      )
    )
    (symbol "power:GND" (power)
      (symbol "GND_1_1"
        (pin power_in line (at 0 0 90) (length 0) (name "GND") (number "1"))
      )
    )
  )

  (symbol (lib_id "MCU_Custom:SensorChip") (at 50 50 0) (unit 1)
    (property "Reference" "U1")
    (property "Value" "BME280")
  )
  (symbol (lib_id "Device:R_US") (at 75 50 90) (unit 1)
    (property "Reference" "R1")
    (property "Value" "4.7k")
  )
  (symbol (lib_id "Device:Q_NPN_BCE") (at 100 50 0) (mirror x) (unit 1)
    (property "Reference" "Q1")
    (property "Value" "2N3904")
  )
  (symbol (lib_id "power:GND") (at 50 65 0) (unit 1) (property "Reference" "#PWR1") (property "Value" "GND"))
  (symbol (lib_id "power:GND") (at 102.54 35 0) (unit 1) (property "Reference" "#PWR2") (property "Value" "GND"))

  (wire (pts (xy 57.62 50) (xy 71.19 50)))
  (wire (pts (xy 78.81 50) (xy 94.92 50)))
  (wire (pts (xy 50 55.08) (xy 50 65)))
  (wire (pts (xy 102.54 44.92) (xy 102.54 35)))
)"##;

    let imported = import_kicad_sch(sch, &ImportOptions::default()).unwrap();
    assert!(imported.verified);
    assert!(imported.dsl.contains("ic:U1 \"BME280\""));
    assert!(imported.dsl.contains("resistor:R1 \"4.7k\""));
    assert!(imported.dsl.contains("transistor:Q1 \"2N3904\""));

    let err = import_kicad_sch(
        sch,
        &ImportOptions {
            strict: true,
            ..Default::default()
        },
    )
    .unwrap_err();
    match err {
        Error::Diagnostics(diags) => {
            assert!(diags.iter().any(|d| d.code == "unmapped-symbol"));
        }
        other => panic!("expected unmapped-symbol error, got {other:?}"),
    }
}

#[test]
fn hierarchical_subsheet_warns_in_default_mode_and_errors_in_strict_mode() {
    let sch = r##"(kicad_sch (version 20231120)
  (lib_symbols
    (symbol "Device:R"
      (symbol "R_1_1"
        (pin passive line (at 0 3.81 270) (length 1.27) (name "~") (number "1"))
        (pin passive line (at 0 -3.81 90) (length 1.27) (name "~") (number "2"))
      )
    )
  )
  (symbol (lib_id "Device:R") (at 50 50 0) (unit 1)
    (property "Reference" "R1") (property "Value" "1k"))
  (sheet (at 80 50) (size 20 20)
    (property "Sheetname" "PowerStage")
  )
)"##;
    let res = import_kicad_sch(sch, &ImportOptions::default()).unwrap();
    assert!(res.verified);
    assert!(res.warnings.iter().any(|w| w.code == "unsupported-sheet"));

    let err = import_kicad_sch(
        sch,
        &ImportOptions {
            strict: true,
            ..Default::default()
        },
    )
    .unwrap_err();
    match err {
        Error::Diagnostics(diags) => {
            assert!(diags.iter().any(|d| d.code == "unsupported-sheet"));
        }
        other => panic!("expected unsupported-sheet error, got {other:?}"),
    }
}

#[test]
fn export_kicad_netlist_produces_parseable_sexp() {
    let src = r#"
source:V1 "5 V" at (100, 120) #blue [type=voltage-dc]
resistor:R1 "10 k\Omega" at (240, 120) #amber
ground:G1 at (240, 240) #slate
V1.positive -> R1.in #amber [ortho net=vcc]
R1.out -> G1.in #slate [ortho]
V1.negative -> G1.in #slate [ortho]
"#;
    let net = export_kicad_netlist(src).unwrap();
    let parsed = sexp::parse(&net).unwrap();
    assert_eq!(parsed.tag(), Some("export"));
    assert!(net.contains("(comp (ref \"R1\")"));
    assert!(net.contains("(name \"vcc\")"));
    assert!(net.contains("(name \"GND\")"));
}

#[test]
fn sexp_parser_guards_deep_nesting() {
    let deep = format!("{}{}", "(".repeat(200), ")".repeat(200));
    let err = sexp::parse(&deep).unwrap_err();
    assert_eq!(err.code, "sexp-depth");
}

#[test]
fn opamp_diode_polarity_and_global_labels_verify_topology() {
    let sch = r##"(kicad_sch (version 20231120)
  (lib_symbols
    (symbol "Amplifier_Operational:LM358"
      (symbol "LM358_1_1"
        (pin input line (at -5.08 2.54 0) (length 2.54) (name "+") (number "3"))
        (pin input line (at -5.08 -2.54 0) (length 2.54) (name "-") (number "2"))
        (pin output line (at 5.08 0 180) (length 2.54) (name "~") (number "1"))
      )
    )
    (symbol "Device:D"
      (symbol "D_1_1"
        (pin passive line (at -3.81 0 0) (length 2.54) (name "K") (number "1"))
        (pin passive line (at 3.81 0 180) (length 2.54) (name "A") (number "2"))
      )
    )
    (symbol "Device:R"
      (symbol "R_1_1"
        (pin passive line (at 0 3.81 270) (length 1.27) (name "~") (number "1"))
        (pin passive line (at 0 -3.81 90) (length 1.27) (name "~") (number "2"))
      )
    )
  )
  (symbol (lib_id "Amplifier_Operational:LM358") (at 60 60 0) (unit 1)
    (property "Reference" "U1") (property "Value" "LM358"))
  (symbol (lib_id "Device:D") (at 90 60 180) (unit 1)
    (property "Reference" "D1") (property "Value" "1N4148"))
  (symbol (lib_id "Device:R") (at 120 60 90) (unit 1)
    (property "Reference" "R1") (property "Value" "10k"))

  (wire (pts (xy 65.08 60) (xy 86.19 60)))
  (global_label "FB" (at 93.81 60 0))
  (global_label "FB" (at 54.92 62.54 0))
  (wire (pts (xy 93.81 60) (xy 116.19 60)))
)"##;
    let res = import_kicad_sch(sch, &ImportOptions::default()).unwrap();
    assert!(res.verified);
    assert!(res.dsl.contains("amplifier:U1 \"LM358\""));
    assert!(res.dsl.contains("diode:D1 \"1N4148\""));
    // Verify U1.out connects to D1.anode (since D1 is rotated 180°, pin 2 A is at 90 - 3.81 = 86.19!)
    assert!(
        res.dsl.contains("D1.anode") && res.dsl.contains("U1.out"),
        "expected diode anode connected to opamp out:\n{}",
        res.dsl
    );
    assert!(
        res.dsl.contains("D1.cathode") && res.dsl.contains("U1.negative"),
        "expected global label FB connecting D1.cathode, R1.in, and U1.negative:\n{}",
        res.dsl
    );
}

#[cfg(feature = "cli")]
#[test]
fn cli_import_and_export_netlist_via_stdio() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let bin = env!("CARGO_BIN_EXE_schemd-kicad");
    let mut child = Command::new(bin)
        .args(["import", "--layout", "auto"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(RC_KICAD_SCH.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "import failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let dsl = String::from_utf8(out.stdout).unwrap();
    assert!(dsl.contains("resistor:R1"));

    let mut child2 = Command::new(bin)
        .args(["export-netlist"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child2
        .stdin
        .take()
        .unwrap()
        .write_all(dsl.as_bytes())
        .unwrap();
    let out2 = child2.wait_with_output().unwrap();
    assert!(
        out2.status.success(),
        "export-netlist failed: {}",
        String::from_utf8_lossy(&out2.stderr)
    );
    let net = String::from_utf8(out2.stdout).unwrap();
    assert!(net.contains("(export (version \"E\")"));
    assert!(net.contains("(comp (ref \"R1\")"));
}

#[test]
fn directed_references_leave_exported_kicad_netlist_unchanged() {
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
    let a = export_kicad_netlist(base).unwrap();
    let b = export_kicad_netlist(&annotated).unwrap();
    assert_eq!(a, b);
}
