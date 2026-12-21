//! CLI for importing KiCad `.kicad_sch` schematics into `schemd` and exporting
//! KiCad S-expression netlists (`.net`) from `schemd`.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::process::ExitCode;

use schemd_kicad::{ImportOptions, LayoutMode, Standard, export_kicad_netlist, import_kicad_sch};

const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;

fn read_input(path: Option<&str>) -> Result<String, String> {
    let mut input = String::new();
    match path {
        None | Some("-") => {
            io::stdin()
                .lock()
                .take(MAX_INPUT_BYTES as u64 + 1)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
        }
        Some(p) => {
            File::open(p)
                .map_err(|e| format!("{p}: {e}"))?
                .take(MAX_INPUT_BYTES as u64 + 1)
                .read_to_string(&mut input)
                .map_err(|e| format!("{p}: {e}"))?;
        }
    }
    if input.len() > MAX_INPUT_BYTES {
        return Err("input exceeds 16 MiB limit".to_owned());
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

fn print_help() {
    println!(
        "schemd-kicad <import|export-netlist> [OPTIONS] [INPUT]\n\n\
         COMMANDS:\n  \
           import                   Import a KiCad 6/7/8/9 .kicad_sch file to schemd DSL\n  \
           export-netlist           Export a KiCad S-expression .net netlist from schemd DSL\n\n\
         OPTIONS:\n  \
           --strict                 Fail on hierarchical sub-sheets or unmapped symbols\n  \
           --layout <preserve|auto> Placement mode for import (default: preserve)\n  \
           --scale <N>              Coordinate scale in schemd units/mm (default: 10)\n  \
           --standard <ieee|iec>    Symbol standard for import (default: ieee)\n  \
           --no-verify              Skip netlist equivalence verification on import\n  \
           --title <TITLE>          Override imported schematic title\n  \
           -o, --output <FILE>      Write output to FILE instead of stdout\n  \
           -V, --version            Print version\n  \
           -h, --help               Print this help"
    );
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let Some(cmd) = args.next() else {
        print_help();
        return Ok(());
    };
    if matches!(cmd.as_str(), "-h" | "--help") {
        print_help();
        return Ok(());
    }
    if matches!(cmd.as_str(), "-V" | "--version") {
        println!("schemd-kicad {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let is_import = match cmd.as_str() {
        "import" => true,
        "export-netlist" => false,
        other => {
            return Err(format!(
                "unknown command '{other}' (use import or export-netlist)"
            ));
        }
    };

    let mut strict = false;
    let mut layout = LayoutMode::Preserve;
    let mut scale = 10.0;
    let mut standard = Standard::Ieee;
    let mut verify_topology = true;
    let mut title = None;
    let mut input_path = None;
    let mut output_path = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--strict" => strict = true,
            "--no-verify" => verify_topology = false,
            "--layout" => {
                let m = args
                    .next()
                    .ok_or_else(|| "expected preserve or auto after --layout".to_owned())?;
                layout = match m.as_str() {
                    "preserve" => LayoutMode::Preserve,
                    "auto" => LayoutMode::Auto,
                    _ => return Err(format!("unknown layout '{m}' (use preserve or auto)")),
                };
            }
            "--scale" => {
                let s = args
                    .next()
                    .ok_or_else(|| "expected number after --scale".to_owned())?;
                scale = s
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .ok_or_else(|| format!("invalid scale '{s}'"))?;
            }
            "--standard" => {
                let st = args
                    .next()
                    .ok_or_else(|| "expected ieee or iec after --standard".to_owned())?;
                standard = st.parse().map_err(|e: schemd_core::Error| e.to_string())?;
            }
            "--title" => {
                title = Some(
                    args.next()
                        .ok_or_else(|| "expected title after --title".to_owned())?,
                );
            }
            "-o" | "--output" => {
                output_path = Some(
                    args.next()
                        .ok_or_else(|| "expected file path after -o/--output".to_owned())?,
                );
            }
            "-h" | "--help" => {
                print_help();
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

    let input = read_input(input_path.as_deref())?;
    if is_import {
        let res = import_kicad_sch(
            &input,
            &ImportOptions {
                strict,
                layout,
                scale,
                standard,
                title,
                verify_topology,
            },
        )
        .map_err(|e| e.to_string())?;
        for w in &res.warnings {
            eprintln!("{w}");
        }
        write_output(output_path.as_deref(), res.dsl.as_bytes())
    } else {
        let netlist = export_kicad_netlist(&input).map_err(|e| e.to_string())?;
        write_output(output_path.as_deref(), netlist.as_bytes())
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("schemd-kicad: {e}");
            ExitCode::FAILURE
        }
    }
}
