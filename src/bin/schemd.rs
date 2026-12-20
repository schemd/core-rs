//! Native `schemd` compiler CLI with multi-error diagnostics, label-overlap
//! auditing, structured emitters, and `resvg`-compatible / `@schemd/core`-compatible SVG output.
use schemd_core::{
    Compiler, Mode, Options, Palette, RenderOptions, parse_fence, render_diagnostics,
};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::process::ExitCode;

#[derive(Clone, Copy)]
enum OutputFormat {
    Resvg,
    Static,
    EmbeddedCss,
    Full,
}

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
        return Err("input too long".to_owned());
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

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut check = false;
    let mut warn_overlaps = false;
    let mut info = None;
    let mut format = OutputFormat::Resvg;
    let mut emit = EmitKind::Svg;
    let mut palette = Palette::Light;
    let mut standalone = true;
    let mut input_path: Option<String> = None;
    let mut output_path: Option<String> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--check" => check = true,
            "--warn-overlaps" => warn_overlaps = true,
            "--fence" => {
                info = Some(
                    args.next()
                        .ok_or_else(|| "expected Markdown info string after --fence".to_owned())?,
                )
            }
            "--mode" => {
                let m = args
                    .next()
                    .ok_or_else(|| "expected mode after --mode".to_owned())?;
                format = match m.as_str() {
                    "resvg" => OutputFormat::Resvg,
                    "static" => {
                        standalone = false;
                        OutputFormat::Static
                    }
                    "embedded-css" => {
                        standalone = false;
                        OutputFormat::EmbeddedCss
                    }
                    "full" => {
                        standalone = false;
                        OutputFormat::Full
                    }
                    _ => {
                        return Err(format!(
                            "unknown mode '{m}' (use resvg, static, embedded-css, or full)"
                        ));
                    }
                };
            }
            "--emit" => {
                let k = args
                    .next()
                    .ok_or_else(|| "expected output kind after --emit".to_owned())?;
                emit = match k.as_str() {
                    "svg" => EmitKind::Svg,
                    "json" => EmitKind::Json,
                    "snapshot" => EmitKind::Snapshot,
                    "description" => EmitKind::Description,
                    "format" => EmitKind::Format,
                    "ast" => EmitKind::Ast,
                    _ => {
                        return Err(format!(
                            "unknown emit kind '{k}' (use svg, json, snapshot, description, format, or ast)"
                        ));
                    }
                };
            }
            "--palette" => {
                let p = args
                    .next()
                    .ok_or_else(|| "expected light or dark after --palette".to_owned())?;
                palette = match p.as_str() {
                    "light" => Palette::Light,
                    "dark" => Palette::Dark,
                    _ => return Err(format!("unknown palette '{p}' (use light or dark)")),
                };
            }
            "--standalone" => standalone = true,
            "-o" | "--output" => {
                output_path = Some(
                    args.next()
                        .ok_or_else(|| "expected file path after -o/--output".to_owned())?,
                );
            }
            "-h" | "--help" => {
                println!(
                    "schemd [OPTIONS] [INPUT]\n\n\
                     OPTIONS:\n  \
                       --check                  Validate input and report all diagnostics\n  \
                       --warn-overlaps          Report geometric label overlaps to stderr\n  \
                       --fence <INFO>           Markdown fence options (e.g. 'schemd standard=\"iec\"')\n  \
                       --emit <KIND>            Output kind: svg (default), json, snapshot, description, format, ast\n  \
                       --mode <MODE>            SVG mode: resvg (default), static, embedded-css, full\n  \
                       --palette <PALETTE>      SVG palette: light (default), dark\n  \
                       --standalone             Emit bare <svg> instead of <figure> wrapper\n  \
                       -o, --output <FILE>      Write output to FILE instead of stdout\n  \
                       -V, --version            Print version and target @schemd/core version\n  \
                       -h, --help               Print this help"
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
    let max = Options::default().limits.source_characters * 3;
    let input = read_input(input_path.as_deref(), max)?;
    let mut compiler = Compiler::default();

    if check {
        let errors = compiler.diagnose(&input, opts);
        if !errors.is_empty() {
            return Err(render_diagnostics(&input, &errors));
        }
        if warn_overlaps {
            let doc = compiler
                .compile_with(&input, opts)
                .map_err(|e| e.render_report(&input))?;
            let overlaps = doc.check_label_overlaps();
            for ov in &overlaps {
                let id = doc.components()[ov.component].id;
                if let Some(pos) = ov.suggested_label_pos {
                    eprintln!(
                        "warning[label-overlap]: {id} ({}) overlaps {} #{}; try [label-pos={pos}]",
                        ov.label_role, ov.target_kind, ov.target_index
                    );
                } else {
                    eprintln!(
                        "warning[label-overlap]: {id} ({}) overlaps {} #{}",
                        ov.label_role, ov.target_kind, ov.target_index
                    );
                }
            }
        }
        return Ok(());
    }

    let doc = compiler
        .compile_with(&input, opts)
        .map_err(|e| e.render_report(&input))?;
    if warn_overlaps {
        for ov in doc.check_label_overlaps() {
            let id = doc.components()[ov.component].id;
            if let Some(pos) = ov.suggested_label_pos {
                eprintln!(
                    "warning[label-overlap]: {id} ({}) overlaps {} #{}; try [label-pos={pos}]",
                    ov.label_role, ov.target_kind, ov.target_index
                );
            } else {
                eprintln!(
                    "warning[label-overlap]: {id} ({}) overlaps {} #{}",
                    ov.label_role, ov.target_kind, ov.target_index
                );
            }
        }
    }

    let payload = match emit {
        EmitKind::Svg => match format {
            OutputFormat::Resvg => doc.to_resvg_svg(palette),
            OutputFormat::Static => doc.render(RenderOptions {
                mode: Mode::Static,
                standalone,
                palette: if standalone { Some(palette) } else { None },
                ..Default::default()
            }),
            OutputFormat::EmbeddedCss => doc.render(RenderOptions {
                mode: Mode::EmbeddedCss,
                standalone,
                ..Default::default()
            }),
            OutputFormat::Full => doc.render(RenderOptions {
                mode: Mode::Full,
                standalone,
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
