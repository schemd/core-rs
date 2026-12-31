//! Native `schemd` compiler CLI with diagnostics, overlap auditing, structured emitters, and SVG output.
use schemd_core::{
    Compiler, Document, Mode, Options, Palette, RenderOptions, parse_fence, render_diagnostics,
};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::process::ExitCode;

#[derive(Clone, Copy)]
enum EmitKind {
    Svg,
    Json,
    Snapshot,
    Description,
    Format,
    Ast,
}

fn read_input(path: Option<&str>, max: usize) -> Result<String, String> {
    let mut input = String::new();
    match path {
        None | Some("-") => {
            io::stdin()
                .lock()
                .take(max as u64 + 1)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
        }
        Some(p) => {
            File::open(p)
                .map_err(|e| format!("{p}: {e}"))?
                .take(max as u64 + 1)
                .read_to_string(&mut input)
                .map_err(|e| format!("{p}: {e}"))?;
        }
    }
    if input.len() > max {
        return Err("input too long".into());
    }
    Ok(input)
}

fn write_output(path: Option<&str>, content: &[u8]) -> Result<(), String> {
    match path {
        None | Some("-") => io::stdout()
            .lock()
            .write_all(content)
            .map_err(|e| e.to_string()),
        Some(p) => fs::write(p, content).map_err(|e| format!("{p}: {e}")),
    }
}

fn warn(doc: &Document<'_>) {
    for ov in doc.check_label_overlaps() {
        let id = doc.components()[ov.component].id;
        let advice = ov
            .suggested_label_pos
            .map_or(String::new(), |p| format!("; try [label-pos={p}]"));
        eprintln!(
            "warning[label-overlap]: {id} ({}) overlaps {} #{}{advice}",
            ov.label_role, ov.target_kind, ov.target_index
        );
    }
    for ov in doc.check_annotation_overlaps() {
        eprintln!(
            "warning[annotation-overlap]: line {} overlaps {} #{}",
            doc.annotations()[ov.annotation].line,
            ov.target_kind,
            ov.target_index
        );
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (mut check, mut warn_overlaps, mut standalone) = (false, false, true);
    let (mut info, mut input_path, mut output_path) = (None, None, None);
    let (mut mode, mut emit, mut palette) = (None, EmitKind::Svg, Palette::Light);

    let next = |args: &mut std::iter::Skip<std::env::Args>, flag: &str| {
        args.next()
            .ok_or_else(|| format!("missing value after {flag}"))
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--check" => check = true,
            "--warn-overlaps" => warn_overlaps = true,
            "--standalone" => standalone = true,
            "--fence" => info = Some(next(&mut args, "--fence")?),
            "-o" | "--output" => output_path = Some(next(&mut args, "-o/--output")?),
            "--mode" => {
                let m = next(&mut args, "--mode")?;
                mode = match m.as_str() {
                    "resvg" => None,
                    "static" => {
                        standalone = false;
                        Some(Mode::Static)
                    }
                    "embedded-css" => {
                        standalone = false;
                        Some(Mode::EmbeddedCss)
                    }
                    "full" => {
                        standalone = false;
                        Some(Mode::Full)
                    }
                    _ => return Err(format!("unknown mode '{m}'")),
                };
            }
            "--emit" => {
                let k = next(&mut args, "--emit")?;
                emit = match k.as_str() {
                    "svg" => EmitKind::Svg,
                    "json" => EmitKind::Json,
                    "snapshot" => EmitKind::Snapshot,
                    "description" => EmitKind::Description,
                    "format" => EmitKind::Format,
                    "ast" => EmitKind::Ast,
                    _ => return Err(format!("unknown emit kind '{k}'")),
                };
            }
            "--palette" => {
                let p = next(&mut args, "--palette")?;
                palette = match p.as_str() {
                    "light" => Palette::Light,
                    "dark" => Palette::Dark,
                    _ => return Err(format!("unknown palette '{p}'")),
                };
            }
            "-h" | "--help" => {
                println!(
                    "schemd [OPTIONS] [INPUT]\n\
                     --check, --warn-overlaps, --fence <INFO>, --emit <svg|json|snapshot|description|format|ast>,\n\
                     --mode <resvg|static|embedded-css|full>, --palette <light|dark>, --standalone, -o <FILE>, -V, -h"
                );
                return Ok(());
            }
            "-V" | "--version" => {
                println!(
                    "schemd-core {} (core {})",
                    env!("CARGO_PKG_VERSION"),
                    schemd_core::CORE_VERSION
                );
                return Ok(());
            }
            other if !other.starts_with('-') || other == "-" => {
                if input_path.is_some() {
                    return Err(format!("unexpected extra input '{other}'"));
                }
                input_path = Some(other.to_owned());
            }
            _ => return Err(format!("unexpected argument '{arg}'")),
        }
    }

    let opts = info
        .as_deref()
        .map(parse_fence)
        .transpose()
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let input = read_input(
        input_path.as_deref(),
        Options::default().limits.source_characters * 3,
    )?;
    let mut compiler = Compiler::default();

    if check {
        let errors = compiler.diagnose(&input, opts);
        if !errors.is_empty() {
            return Err(render_diagnostics(&input, &errors));
        }
        if warn_overlaps {
            warn(
                &compiler
                    .compile_with(&input, opts)
                    .map_err(|e| e.render_report(&input))?,
            );
        }
        return Ok(());
    }

    let doc = compiler
        .compile_with(&input, opts)
        .map_err(|e| e.render_report(&input))?;
    if warn_overlaps {
        warn(&doc);
    }

    let payload = match emit {
        EmitKind::Svg => match mode {
            None => doc.to_resvg_svg(palette),
            Some(m) => doc.render(RenderOptions {
                mode: m,
                standalone,
                palette: (m == Mode::Static && standalone).then_some(palette),
                ..Default::default()
            }),
        }
        .map_err(|e| e.render_report(&input))?,
        EmitKind::Json => doc.document_json(),
        EmitKind::Snapshot => doc.snapshot(),
        EmitKind::Description => format!("{}\n", doc.describe().text),
        EmitKind::Format => doc.format(),
        EmitKind::Ast => format!("{:#?}\n", doc.to_ast()),
    };
    write_output(output_path.as_deref(), payload.as_bytes())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            if e.starts_with("error[") {
                eprint!("{e}");
            } else {
                eprintln!("schemd: {e}");
            }
            ExitCode::FAILURE
        }
    }
}
