//! SPICE ignores case and reads `gnd` as node `0`. Exported names must keep
//! every net and device apart under those rules.

use std::collections::BTreeSet;

use schemd_core::{Compiler, Document};
use schemd_spice::{ExportOptions, ExportOutput, ImportOptions, export_source, import_spice};

type Groups = BTreeSet<BTreeSet<String>>;

/// Pins joined by each net, as `ID.port`. Every ground symbol counts as the one
/// pin `0`, and power symbols are left out because SPICE has no card for them.
fn pin_groups(doc: &Document<'_>) -> Groups {
    let parts = doc.components();
    let mut ground = BTreeSet::new();
    let mut groups = Groups::new();
    for net in doc.nets() {
        let is_ground = net
            .terminals
            .iter()
            .any(|t| parts[t.component].kind == "ground");
        let pins = net
            .terminals
            .iter()
            .filter(|t| !matches!(parts[t.component].kind, "ground" | "power"))
            .map(|t| format!("{}.{}", parts[t.component].id, t.port));
        if is_ground {
            ground.extend(pins);
        } else {
            groups.insert(pins.collect());
        }
    }
    if !ground.is_empty() {
        ground.insert("0".to_owned());
        groups.insert(ground);
    }
    groups.retain(|g| g.len() >= 2);
    groups
}

fn groups_of(source: &str) -> Groups {
    pin_groups(&Compiler::default().compile(source).unwrap())
}

/// Export `source`, import the deck again, and return both the export and the
/// pin groups of the imported drawing.
fn export_and_reimport(source: &str) -> (ExportOutput, Groups) {
    let exported = export_source(source, &ExportOptions::default()).unwrap();
    let imported = import_spice(&exported.netlist, &ImportOptions::default()).unwrap();
    assert!(imported.verified);
    let groups = groups_of(&imported.dsl);
    (exported, groups)
}

/// Require that the round trip keeps the pin groups, and return the export.
fn round_trip(source: &str) -> ExportOutput {
    let (exported, groups) = export_and_reimport(source);
    assert_eq!(groups_of(source), groups, "netlist:\n{}", exported.netlist);
    exported
}

#[track_caller]
fn assert_cards(exported: &ExportOutput, cards: &[&str]) {
    for card in cards {
        assert!(
            exported.netlist.lines().any(|line| line == *card),
            "missing card '{card}' in:\n{}",
            exported.netlist
        );
    }
}

/// Four resistors on two nets with the given names, and a ground symbol.
fn two_nets(first: &str, second: &str) -> String {
    format!(
        r#"
resistor:R1 "1 k\Omega" at (120, 120) #amber
resistor:R2 "2 k\Omega" at (320, 120) #amber
resistor:R3 "3 k\Omega" at (120, 320) #amber
resistor:R4 "4 k\Omega" at (320, 320) #amber
ground:G1 at (520, 460) #slate
R1.out -> R2.in #amber [ortho{first}]
R3.out -> R4.in #amber [ortho{second}]
R2.out -> G1.in #slate [ortho]
R4.out -> G1.in #slate [ortho]
R1.in -> R3.in #amber [ortho net=top]
"#
    )
}

#[test]
fn nets_that_differ_only_in_case_stay_apart() {
    let exported = round_trip(&two_nets(" net=MID", " net=mid"));
    assert_cards(
        &exported,
        &[
            "R1 top MID 1k",
            "R2 MID 0 2k",
            "R3 top mid_2 3k",
            "R4 mid_2 0 4k",
        ],
    );
    assert!(exported.node_map.values().any(|n| n == "mid_2"));
}

#[test]
fn suffixed_name_does_not_take_a_name_in_another_case() {
    let source = two_nets(" net=MID_2", " net=MID").replace("net=top", "net=mid");
    let exported = round_trip(&source);
    assert_cards(
        &exported,
        &["R1 mid_3 MID_2 1k", "R3 mid_3 MID 3k", "R4 MID 0 4k"],
    );
}

#[test]
fn net_named_gnd_is_not_the_ground_symbol() {
    for name in ["GND", "gnd", "Gnd"] {
        let exported = round_trip(&two_nets(&format!(" net={name}"), " net=mid"));
        assert_cards(
            &exported,
            &[&format!("R1 top {name}_2 1k"), &format!("R2 {name}_2 0 2k")],
        );
    }
}

#[test]
fn power_rail_labelled_gnd_is_not_the_ground_symbol() {
    let source = two_nets("", " net=mid")
        + "power:P1 \"gnd\" at (220, 40) #blue\nP1.in -> R1.out #blue [ortho]\n";
    let exported = round_trip(&source);
    assert_cards(&exported, &["R1 top GND_2 1k", "R2 GND_2 0 2k"]);
}

#[test]
fn net_named_gnd_is_the_reference_without_a_ground_symbol() {
    let source = r#"
source:V1 "5 V" at (120, 120) #blue [type=voltage-dc]
resistor:R1 "1 k\Omega" at (320, 120) #amber
resistor:R2 "2 k\Omega" at (520, 120) #amber
V1.positive -> R1.in #amber [ortho net=top]
R1.out -> R2.in #amber [ortho net=gnd]
V1.negative -> R2.out #slate [ortho net=GND]
"#;
    let (exported, groups) = export_and_reimport(source);
    // The first such net is the reference; the other one is kept apart from it.
    assert_cards(
        &exported,
        &["V1 top GND_2 DC 5", "R1 top gnd 1k", "R2 gnd GND_2 2k"],
    );
    let mut expected = groups_of(source);
    let reference: BTreeSet<String> = ["R1.out", "R2.in"].map(str::to_owned).into();
    assert!(expected.remove(&reference));
    expected.insert(reference.into_iter().chain(["0".to_owned()]).collect());
    assert_eq!(expected, groups);
}

#[test]
fn automatic_names_skip_named_nets_in_any_case() {
    let exported = round_trip(&two_nets("", " net=n001"));
    assert_cards(
        &exported,
        &["R1 top N002 1k", "R2 N002 0 2k", "R3 top n001 3k"],
    );
}

#[test]
fn power_rails_and_named_nets_that_differ_in_case_stay_apart() {
    let source = two_nets("", " net=vcc")
        + "power:P1 \"VCC\" at (220, 40) #blue\nP1.in -> R1.out #blue [ortho]\n";
    let exported = round_trip(&source);
    assert_cards(
        &exported,
        &["R1 top VCC 1k", "R2 VCC 0 2k", "R3 top vcc_2 3k"],
    );
}

#[test]
fn floating_pins_stay_apart_from_nets_and_each_other() {
    // R5.out floats beside a net that already has its name; the open pins of
    // C1 and c1 differ only in case.
    let source = two_nets(" net=nc_r5_out", " net=mid")
        + r#"
resistor:R5 "5 k\Omega" at (520, 120) #amber
capacitor:C1 "1 nF" at (720, 120) #cyan
capacitor:c1 "2 nF" at (720, 320) #cyan
R5.in -> R1.in #amber [ortho]
C1.in -> R1.in #amber [ortho]
c1.in -> R1.in #amber [ortho]
"#;
    let (exported, groups) = export_and_reimport(&source);
    assert_cards(
        &exported,
        &[
            "R1 top nc_r5_out 1k",
            "R5 top NC_R5_out_2 5k",
            "C1 top NC_C1_out 1n",
            "c1_2 top NC_c1_out_2 2n",
        ],
    );
    let messages: Vec<&str> = exported
        .warnings
        .iter()
        .filter(|w| w.code == "floating-pin")
        .map(|w| w.message.as_str())
        .collect();
    assert_eq!(messages.len(), 3);
    assert!(messages[0].ends_with("floating node NC_R5_out_2"));
    // The device c1 is exported as c1_2.
    let expected: Groups = groups_of(&source)
        .into_iter()
        .map(|g| g.into_iter().map(|p| p.replace("c1.", "c1_2.")).collect())
        .collect();
    assert_eq!(expected, groups);
}

#[test]
fn device_references_that_differ_only_in_case_stay_apart() {
    let source = r#"
source:V1 "AC 1V" at (80, 140) #blue [type=voltage-ac]
transformer:T1 "2:1" at (260, 140) #purple [core=iron dots=same]
transformer:t1 "1:3" at (260, 400) #purple [core=iron dots=same]
resistor:R1 "1 k\Omega" at (520, 140) #amber
resistor:r1 "2 k\Omega" at (520, 400) #amber
ground:G1 at (700, 560) #slate
V1.positive -> T1.primary-in #amber [ortho net=in]
V1.positive -> t1.primary-in #amber [ortho net=in]
V1.negative -> G1.in #slate [ortho]
T1.primary-out -> G1.in #slate [ortho]
t1.primary-out -> G1.in #slate [ortho]
T1.secondary-in -> R1.in #amber [ortho net=a]
t1.secondary-in -> r1.in #amber [ortho net=b]
T1.secondary-out -> G1.in #slate [ortho]
t1.secondary-out -> G1.in #slate [ortho]
R1.out -> G1.in #slate [ortho]
r1.out -> G1.in #slate [ortho]
"#;
    let (exported, groups) = export_and_reimport(source);
    assert_cards(
        &exported,
        &[
            "K_T1 L_T1_P L_T1_S 0.99",
            "K_t1_2 L_t1_P_2 L_t1_S_2 0.99",
            "R1 a 0 1k",
            "r1_2 b 0 2k",
        ],
    );
    // Imported parts take the names of their cards.
    let expected: Groups = groups_of(source)
        .into_iter()
        .map(|g| {
            g.into_iter()
                .map(|p| {
                    p.replace("T1.", "K_T1.")
                        .replace("t1.", "K_t1_2.")
                        .replace("r1.", "r1_2.")
                })
                .collect()
        })
        .collect();
    assert_eq!(expected, groups);
}

#[test]
fn power_rail_on_reference_gnd_net_does_not_emit_shorted_supply() {
    let source = r#"
resistor:R1 "1 k\Omega" at (120, 120) #amber
power:P1 "5 V" at (260, 120) #blue [type=vcc]
R1.in -> R1.out #amber [ortho net=GND]
P1.in -> R1.out #blue [ortho]
"#;
    let exported = export_source(source, &ExportOptions::default()).unwrap();
    assert!(
        !exported.netlist.lines().any(|l| l.starts_with("V_P1 ")),
        "must not emit shorted supply on reference GND net:\n{}",
        exported.netlist
    );
}
