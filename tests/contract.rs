mod common;

use common::json::{self, Value};
use schemd_core::*;
use std::collections::{BTreeMap, BTreeSet};

fn contract() -> Value {
    let data = json::parse(include_str!("contract.json")).unwrap();
    assert_eq!(data["format"], Value::Int(1));
    assert_eq!(data["core"].as_str(), Some(CORE_VERSION));
    data
}

#[test]
fn terminal_examples() {
    let data = contract();
    let mut count = 0;
    let kinds = data["terminals"]["byKind"].as_object().unwrap();
    assert_eq!(KINDS.len(), kinds.len());
    for (kind, cases) in kinds {
        for ex in cases.as_array().unwrap() {
            let attrs: Vec<_> = ex["options"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            let source = format!(
                "{kind}:X at (0,0) #blue{}",
                if attrs.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", attrs.join(" "))
                }
            );
            let doc = compile(&source).unwrap_or_else(|e| panic!("{source} {e}"));
            let c = &doc.components()[0];
            assert_eq!(
                json::str_array(c.ports().map(|p| p.name)),
                ex["ports"],
                "{source}"
            );
            for (name, canon) in ex["aliases"].as_object().unwrap() {
                let canon_str = canon.as_str().unwrap();
                let p = c.port(name).unwrap_or_else(|| panic!("{source} {name}"));
                assert_eq!(p.name, canon_str, "{source} {name}");
                assert_eq!(p.point, c.port(canon_str).unwrap().point);
            }
            for v in ex["additionalPorts"].as_array().into_iter().flatten() {
                let name = v.as_str().unwrap();
                assert_eq!(c.port(name).unwrap().name, name);
            }
            #[cfg(feature = "svg")]
            assert!(doc.to_svg().unwrap().starts_with("<svg"));
            count += 1;
        }
    }
    eprintln!("verified {count} terminal examples");
}

fn signature(doc: &Document<'_>) -> Value {
    let mut nodes: BTreeMap<String, Value> = BTreeMap::new();
    let mut open = BTreeSet::new();
    for c in doc.components() {
        let ports: Vec<_> = c.ports().map(|p| p.name).collect();
        let mut node_map = BTreeMap::new();
        node_map.insert("kind".to_owned(), json::str_val(c.kind));
        node_map.insert("ports".to_owned(), json::str_array(ports.iter().copied()));
        for k in ["type", "control", "standard", "style", "core", "dots"] {
            if let Some(v) = c.option(k) {
                node_map.insert(k.to_owned(), json::str_val(v));
            }
        }
        nodes.insert(c.id.to_owned(), Value::Object(node_map));
        for name in ports {
            open.insert(format!("{}.{name}", c.id));
        }
    }
    let mut nets = Vec::new();
    for net in doc.nets() {
        let mut group = Vec::new();
        for t in &net.terminals {
            let id = doc.components()[t.component].id;
            let key = format!("{}.{}", id, t.port);
            if !open.remove(&key) {
                nodes
                    .get_mut(id)
                    .unwrap()
                    .object_mut()
                    .unwrap()
                    .insert("additionalPorts".to_owned(), json::str_array([t.port]));
            }
            group.push(key);
        }
        group.sort();
        nets.push((group, net.name));
    }
    nets.extend(open.into_iter().map(|s| (vec![s], None)));
    nets.sort();

    let mut out = BTreeMap::new();
    out.insert("nodes".to_owned(), Value::Object(nodes));
    out.insert(
        "nets".to_owned(),
        Value::Array(
            nets.iter()
                .map(|(g, _)| Value::Array(g.iter().cloned().map(Value::Str).collect()))
                .collect(),
        ),
    );
    if nets.iter().any(|n| n.1.is_some()) {
        out.insert(
            "netNames".to_owned(),
            Value::Array(nets.iter().map(|n| json::opt_str(n.1)).collect()),
        );
    }
    let refs: Vec<_> = doc
        .annotations()
        .iter()
        .map(|a| {
            let mut fields = BTreeMap::from([
                ("quantity".to_owned(), json::str_val(a.quantity.as_str())),
                ("from".to_owned(), json::str_val(doc.endpoint(a.from))),
                ("to".to_owned(), json::str_val(doc.endpoint(a.to))),
                ("label".to_owned(), json::str_val(a.label)),
                ("side".to_owned(), json::str_val(a.side.as_str())),
            ]);
            match a.quantity {
                Quantity::Voltage(v) => {
                    fields.insert("style".to_owned(), json::str_val(v.as_str()));
                }
                Quantity::Current(v) => {
                    fields.insert("pos".to_owned(), json::str_val(v.as_str()));
                }
                _ => unreachable!(),
            }
            Value::Object(fields)
        })
        .collect();
    if !refs.is_empty() {
        out.insert("annotations".to_owned(), Value::Array(refs));
    }
    Value::Object(out)
}

#[test]
fn semantic_vectors() {
    let data = contract();
    let cases = data["vectors"].as_array().unwrap();
    for case in cases {
        let fence = &case["fence"];
        let mut o = Options {
            title: fence["title"].as_str().unwrap(),
            ..Options::default()
        };
        assert_eq!(fence["bounds"].as_str(), Some("auto"));
        if fence["standard"].as_str() == Some("iec") {
            o.standard = Standard::Iec;
        }
        if let Some(max) = fence["limits"]["components"].as_u64() {
            o.limits.components = max as usize;
        }
        let actual = match compile_with(case["source"].as_str().unwrap(), o) {
            Ok(doc) => signature(&doc),
            Err(e) => json::obj([(
                "error",
                json::obj([
                    (
                        "code",
                        json::str_val(format!("{:?}", e.code).to_ascii_lowercase()),
                    ),
                    ("line", Value::Int(e.line as i64)),
                ]),
            )]),
        };
        assert_eq!(actual, case["expect"], "{}", case["id"]);
    }
    if let Some(path) = std::env::var_os("SCHEMD_REPORT") {
        let results: BTreeMap<String, Value> = cases
            .iter()
            .map(|case| {
                (
                    case["id"].as_str().unwrap().to_owned(),
                    json::str_val("pass"),
                )
            })
            .collect();
        assert_eq!(results.len(), cases.len());
        let report = json::obj([
            (
                "implementation",
                json::str_val(concat!(
                    env!("CARGO_PKG_NAME"),
                    "@",
                    env!("CARGO_PKG_VERSION")
                )),
            ),
            ("core", json::str_val(CORE_VERSION)),
            ("format", Value::Int(1)),
            ("contractSha256", json::str_val(CONTRACT_SHA256)),
            ("results", Value::Object(results)),
        ]);
        std::fs::write(path, report.to_pretty_string()).unwrap();
    }
    eprintln!("verified {} semantic vectors", cases.len());
}

#[test]
#[cfg(feature = "svg")]
#[ignore = "requires a built TypeScript core and the website docs, use node tools/compare.mjs"]
fn workspace() {
    let raw = std::fs::read_to_string(std::env::var("SCHEMD_EXAMPLES").unwrap()).unwrap();
    let examples = json::parse(&raw).unwrap();
    let examples = examples.as_array().unwrap();
    let mut compiler = Compiler::default();
    let mut records = Vec::new();
    for ex in examples {
        let info = ex["info"].as_str().unwrap();
        let doc = compiler
            .compile_with(ex["source"].as_str().unwrap(), parse_fence(info).unwrap())
            .unwrap_or_else(|e| panic!("{info} {e}"));
        let full = doc
            .render(RenderOptions {
                mode: Mode::Full,
                ..Default::default()
            })
            .unwrap();
        let actual = json::obj([
            (
                "recovery",
                json::str_val(parse_schematic_svg(&full).unwrap().source),
            ),
            ("full", json::str_val(full)),
            (
                "embedded",
                json::str_val(
                    doc.render(RenderOptions {
                        mode: Mode::EmbeddedCss,
                        ..Default::default()
                    })
                    .unwrap(),
                ),
            ),
            (
                "svg",
                json::str_val(doc.render(Default::default()).unwrap()),
            ),
            ("json", json::str_val(doc.document_json())),
            ("format", json::str_val(doc.format())),
            ("snapshot", json::str_val(doc.snapshot())),
            ("description", json::str_val(doc.describe().text)),
        ]);
        if std::env::var_os("SCHEMD_ACTUAL").is_none() {
            for (field, value) in actual.as_object().unwrap() {
                if ex[field.as_str()] != *value {
                    let expected = ex[field.as_str()].as_str().unwrap();
                    let got = value.as_str().unwrap();
                    let offset = expected
                        .bytes()
                        .zip(got.bytes())
                        .take_while(|(x, y)| x == y)
                        .count();
                    panic!("{info} {field} diverged at byte {offset}");
                }
            }
        } else {
            records.push(actual);
        }
        let nodes = Value::Array(
            doc.components()
                .iter()
                .map(|c| {
                    Value::Array(vec![
                        json::str_val(c.id),
                        json::str_val(c.kind),
                        json::str_array(c.ports().map(|p| p.name)),
                    ])
                })
                .collect(),
        );
        let id = |t: Terminal<'_>| doc.components()[t.component].id;
        let links = Value::Array(
            doc.wires()
                .iter()
                .map(|w| {
                    Value::Array(vec![
                        json::str_val(id(w.from)),
                        json::str_val(w.from.port),
                        json::str_val(id(w.to)),
                        json::str_val(w.to.port),
                    ])
                })
                .collect(),
        );
        let mut nets: Vec<Value> = doc
            .nets()
            .iter()
            .map(|n| {
                let mut names: Vec<_> = n
                    .terminals
                    .iter()
                    .map(|&t| format!("{}.{}", id(t), t.port))
                    .collect();
                names.sort();
                Value::Array(vec![
                    json::opt_str(n.name),
                    Value::Array(names.into_iter().map(Value::Str).collect()),
                ])
            })
            .collect();
        let mut expected = ex["nets"].as_array().unwrap().clone();
        for n in [&mut nets, &mut expected] {
            n.sort_by_cached_key(Value::to_compact_string);
        }
        assert_eq!(nodes, ex["nodes"], "{info}");
        assert_eq!(links, ex["links"], "{info}");
        assert_eq!(nets, expected, "{info}");
    }
    if let Some(path) = std::env::var_os("SCHEMD_ACTUAL") {
        std::fs::write(path, Value::Array(records).to_compact_string()).unwrap();
    }
    eprintln!(
        "{} examples match core nodes, ports, wires and net membership",
        examples.len()
    );
}

/// `tools/sync.mjs` records what `@schemd/core` writes, and `src/render.rs` writes it by hand.
#[cfg(feature = "svg")]
#[test]
fn styles_and_markers_match_core() {
    let mut lines = include_str!("markup.txt").lines();
    let defs = |mode, source: &str| {
        compile(source)
            .unwrap()
            .render(RenderOptions {
                mode,
                id_prefix: "PROBE",
                ..Default::default()
            })
            .unwrap()
    };
    let port = "port:X at (0,0) #blue";
    for mode in [Mode::EmbeddedCss, Mode::Full] {
        assert!(defs(mode, port).contains(lines.next().unwrap()), "{mode:?}");
    }
    for name in [
        "arrow",
        "open-arrow",
        "dot",
        "triangle",
        "diamond",
        "diamond-filled",
    ] {
        let source = format!(
            "port:A at (0,0) #blue\nport:B at (220,0) #blue\nA.out -> B.in #blue [marker-end={name}]"
        );
        let marker = lines.next().unwrap();
        assert!(marker.contains(&format!("PROBE-marker-{name}\"")));
        assert!(defs(Mode::Static, &source).contains(marker), "{name}");
    }
    assert_eq!(lines.next(), None);
}
