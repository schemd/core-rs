//! Native `schemd` stdin/stdout compiler CLI with rich diagnostic reporting
//! and `resvg`-compatible / `@schemd/core`-compatible SVG output modes.
use schemd_core::{Compiler, Mode, Options, Palette, RenderOptions, parse_fence};
use std::io::{self, Read, Write};
use std::process::ExitCode;

#[derive(Clone, Copy)]
enum OutputFormat {
    Resvg,
    Static,
    EmbeddedCss,
    Full,
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut check = false;
    let mut info = None;
    let mut format = OutputFormat::Resvg;
    let mut palette = Palette::Light;
    let mut standalone = true;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--check" => check = true,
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
            "-h" | "--help" => {
                println!(
                    "schemd [--check] [--fence 'schemd bounds=\"auto\"'] [--mode resvg|static|embedded-css|full] [--palette light|dark] [--standalone] < source.schemd > drawing.svg"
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
            _ => return Err(format!("unexpected argument '{arg}'")),
        }
    }
    let opts = info
        .as_deref()
        .map(parse_fence)
        .transpose()
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let mut input = String::new();
    let max = Options::default().limits.source_characters * 3;
    io::stdin()
        .lock()
        .take(max as u64 + 1)
        .read_to_string(&mut input)
        .map_err(|e| e.to_string())?;
    if input.len() > max {
        return Err("input too long".to_owned());
    }
    let mut compiler = Compiler::default();
    let doc = compiler
        .compile_with(&input, opts)
        .map_err(|e| e.render_report(&input))?;
    if !check {
        let svg = match format {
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
        .map_err(|e| e.render_report(&input))?;
        io::stdout()
            .lock()
            .write_all(svg.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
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
