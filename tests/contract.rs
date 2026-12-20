use schemd_core::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
fn contract() -> Value {
    let data: Value = serde_json::from_str(include_str!("contract.json")).unwrap();
    assert_eq!(data["format"], 1);
    assert_eq!(data["core"], CORE_VERSION);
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
                json!(c.ports().map(|p| p.name).collect::<Vec<_>>()),
                ex["ports"],
                "{source}"
            );
            for (name, canon) in ex["aliases"].as_object().unwrap() {
                let p = c.port(name).unwrap_or_else(|| panic!("{source} {name}"));
                assert_eq!(p.name, canon, "{source} {name}");
                assert_eq!(p.point, c.port(canon.as_str().unwrap()).unwrap().point);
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
    eprintln!("verified {count} terminal examples")
}
fn signature(doc: &Document<'_>) -> Value {
    let mut nodes = BTreeMap::new();
    let mut open = BTreeSet::new();
    for c in doc.components() {
        let ports = c.ports().map(|p| p.name).collect::<Vec<_>>();
        let mut node = json!({"kind":c.kind,"ports":ports});
        for k in ["type", "control", "standard", "style", "core", "dots"] {
            if let Some(v) = c.option(k) {
                node[k] = json!(v)
            }
        }
        nodes.insert(c.id, node);
        for name in ports {
            open.insert(format!("{}.{name}", c.id));
        }
    }
    let mut nets = vec![];
    for net in doc.nets() {
        let mut group = vec![];
        for t in &net.terminals {
            let id = doc.components()[t.component].id;
            let key = format!("{}.{}", id, t.port);
            if !open.remove(&key) {
                nodes.get_mut(id).unwrap()["additionalPorts"] = json!([t.port])
            }
            group.push(key)
        }
        group.sort();
        nets.push((group, net.name));
    }
    nets.extend(open.into_iter().map(|s| (vec![s], None)));
    nets.sort();
    let mut out = json!({"nodes":nodes,"nets":nets.iter().map(|p|&p.0).collect::<Vec<_>>()});
    if nets.iter().any(|n| n.1.is_some()) {
        out["netNames"] = json!(nets.iter().map(|n| n.1).collect::<Vec<_>>())
    }
    out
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
        assert_eq!(fence["bounds"], "auto");
        if fence["standard"] == "iec" {
            o.standard = Standard::Iec
        }
        if let Some(max) = fence["limits"]["components"].as_u64() {
            o.limits.components = max as usize
        }
        let actual = match compile_with(case["source"].as_str().unwrap(), o) {
            Ok(doc) => signature(&doc),
            Err(e) => {
                json!({"error":{"code":format!("{:?}",e.code).to_ascii_lowercase(),"line":e.line}})
            }
        };
        assert_eq!(actual, case["expect"], "{}", case["id"]);
    }
    if let Some(path) = std::env::var_os("SCHEMD_REPORT") {
        let results: BTreeMap<_, _> = cases
            .iter()
            .map(|case| (case["id"].as_str().unwrap(), "pass"))
            .collect();
        assert_eq!(results.len(), cases.len());
        let report = json!({"implementation":concat!(env!("CARGO_PKG_NAME"),"@",env!("CARGO_PKG_VERSION")),
            "core":CORE_VERSION,"format":1,"contractSha256":CONTRACT_SHA256,"results":results});
        std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    }
    eprintln!("verified {} semantic vectors", cases.len())
}

#[test]
#[ignore = "requires a built TypeScript core and the website docs, use node tools/compare.mjs"]
fn workspace() {
    let examples: Vec<Value> =
        serde_json::from_slice(&std::fs::read(std::env::var("SCHEMD_EXAMPLES").unwrap()).unwrap())
            .unwrap();
    let mut compiler = Compiler::default();
    for ex in &examples {
        let info = ex["info"].as_str().unwrap();
        let doc = compiler
            .compile_with(ex["source"].as_str().unwrap(), parse_fence(info).unwrap())
            .unwrap_or_else(|e| panic!("{info} {e}"));
        let nodes: Vec<_> = doc
            .components()
            .iter()
            .map(|c| json!([c.id, c.kind, c.ports().map(|p| p.name).collect::<Vec<_>>()]))
            .collect();
        let id = |t: Terminal<'_>| doc.components()[t.component].id;
        let links: Vec<_> = doc
            .wires()
            .iter()
            .map(|w| json!([id(w.from), w.from.port, id(w.to), w.to.port]))
            .collect();
        let mut nets: Vec<_> = doc
            .nets()
            .iter()
            .map(|n| {
                let mut names: Vec<_> = n
                    .terminals
                    .iter()
                    .map(|&t| format!("{}.{}", id(t), t.port))
                    .collect();
                names.sort();
                json!([n.name, names])
            })
            .collect();
        let mut expected = ex["nets"].as_array().unwrap().clone();
        for n in [&mut nets, &mut expected] {
            n.sort_by_cached_key(Value::to_string)
        }
        assert_eq!(json!(nodes), ex["nodes"], "{info}");
        assert_eq!(json!(links), ex["links"], "{info}");
        assert_eq!(nets, expected, "{info}");
    }
    eprintln!(
        "{} examples match core nodes, ports, wires and net membership",
        examples.len()
    )
}
