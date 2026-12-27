//! Every component kind with options other than the defaults, against `@schemd/core`.
#![cfg(feature = "svg")]
mod common;

use common::json::{self, Value};
use schemd_core::*;

/// Document JSON, then the static, embedded and full figures.
fn outputs(info: &str, source: &str) -> Result<[String; 4], Error> {
    let doc = compile_with(source, parse_fence(info)?)?;
    let render = |mode| {
        doc.render(RenderOptions {
            mode,
            ..Default::default()
        })
    };
    Ok([
        doc.document_json(),
        render(Mode::Static)?,
        render(Mode::EmbeddedCss)?,
        render(Mode::Full)?,
    ])
}

const FIELDS: [&str; 4] = ["json", "svg", "embedded", "full"];

/// FNV-1a, as `tools/sweep.mjs --write` stores it.
fn digest(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |n, b| {
        (n ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    format!("{hash:016x}")
}

#[test]
fn fixed() {
    let cases = json::parse(include_str!("sweep.json")).unwrap();
    let cases = cases.as_array().unwrap();
    let mut wrong = Vec::new();
    for case in cases {
        let row: Vec<_> = case
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let (info, source) = (row[0], row[1]);
        match outputs(info, source) {
            Ok(out) => {
                for ((field, text), expected) in FIELDS.iter().zip(&out).zip(&row[2..]) {
                    if digest(text) != *expected {
                        wrong.push(format!("{field}: {info}\n{source}"))
                    }
                }
            }
            Err(e) => wrong.push(format!("{e}: {info}\n{source}")),
        }
    }
    assert!(
        wrong.is_empty(),
        "{} outputs differ from core {CORE_VERSION}. Run node tools/sweep.mjs for the text.\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    let kinds: std::collections::BTreeSet<_> = cases
        .iter()
        .map(|c| c.as_array().unwrap()[1].as_str().unwrap().split(':').next())
        .collect();
    assert_eq!(kinds.len(), KINDS.len());

    // Standalone resvg, to_svg, and palette-resolved figure modes stay valid on every fixed case.
    for case in cases {
        let row = case.as_array().unwrap();
        let (info, source) = (row[0].as_str().unwrap(), row[1].as_str().unwrap());
        let doc = compile_with(source, parse_fence(info).unwrap()).unwrap();
        let plain = doc.to_svg().unwrap();
        let resvg = doc.to_resvg_svg(Palette::Light).unwrap();
        let standalone = doc
            .render(RenderOptions {
                mode: Mode::Static,
                palette: Some(Palette::Light),
                standalone: true,
                ..Default::default()
            })
            .unwrap();
        assert!(plain.starts_with("<svg ") && plain.ends_with("</svg>"));
        assert!(resvg.starts_with("<svg ") && resvg.ends_with("</svg>"));
        assert!(standalone.starts_with("<svg ") && standalone.ends_with("</svg>"));
    }
}

#[test]
fn ic_pin_named_val_stays_literal() {
    for source in [
        r#"ic:U1 "555" at (200, 200) #blue [left="VAL,CLK" right="OUT,Q"]"#,
        r#"ic:U1 at (200, 200) #blue [left="VAL,CLK" right="OUT"]"#,
    ] {
        let doc = compile(source).unwrap();
        for mode in [Mode::Static, Mode::EmbeddedCss, Mode::Full] {
            let svg = doc
                .render(RenderOptions {
                    mode,
                    ..Default::default()
                })
                .unwrap();
            assert!(
                svg.contains(r#"font-size="10">VAL</text>"#),
                "IC pin VAL was rewritten in {mode:?}: {source}"
            );
        }
    }
}

#[test]
#[ignore = "requires a built TypeScript core, use node tools/sweep.mjs"]
fn random() {
    let raw = std::fs::read_to_string(std::env::var("SCHEMD_SWEEP").unwrap()).unwrap();
    let cases = json::parse(&raw).unwrap();
    let results = cases.as_array().unwrap().iter().map(|case| {
        let [info, source] = ["info", "source"].map(|k| case[k].as_str().unwrap());
        match outputs(info, source) {
            Ok(out) => json::obj(FIELDS.into_iter().zip(out.map(Value::Str))),
            Err(e) => json::obj([("error", json::str_val(e.to_string()))]),
        }
    });
    let results = Value::Array(results.collect()).to_compact_string();
    std::fs::write(std::env::var("SCHEMD_ACTUAL").unwrap(), results).unwrap();
}
