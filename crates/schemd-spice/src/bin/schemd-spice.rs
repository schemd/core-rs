//! CLI for exporting `schemd` schematics to SPICE netlists and importing
//! structural SPICE netlists into `schemd`.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::process::ExitCode;

use schemd_spice::{ExportOptions, ImportOptions, SpiceDialect, export_source, import_spice};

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
        "schemd-spice <export|import> [OPTIONS] [INPUT]\n\n\
         COMMANDS:\n  \
           export                   Export schemd DSL source to a SPICE netlist\n  \
           import                   Import a structural SPICE netlist to schemd DSL\n\n\
         OPTIONS:\n  \
           --strict                 Fail when the conversion would lose or guess information\n  \
           --dialect <ngspice|ltspice>  Target SPICE dialect for export (default: ngspice)\n  \
           --no-models              Omit default .model / .subckt cards on export\n  \
           --no-verify              Skip netlist equivalence verification on import\n  \
           --title <TITLE>          Override output title\n  \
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
        println!("schemd-spice {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let is_export = match cmd.as_str() {
        "export" => true,
        "import" => false,
        other => return Err(format!("unknown command '{other}' (use export or import)")),
    };

    let mut strict = false;
    let mut dialect = SpiceDialect::NgSpice;
    let mut include_models = true;
    let mut verify_topology = true;
    let mut title = None;
    let mut input_path = None;
    let mut output_path = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--strict" => strict = true,
            "--no-models" => include_models = false,
            "--no-verify" => verify_topology = false,
            "--dialect" => {
                let d = args
                    .next()
                    .ok_or_else(|| "expected ngspice or ltspice after --dialect".to_owned())?;
                dialect = match d.as_str() {
                    "ngspice" => SpiceDialect::NgSpice,
                    "ltspice" => SpiceDialect::LtSpice,
                    _ => return Err(format!("unknown dialect '{d}' (use ngspice or ltspice)")),
                };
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
    if is_export {
        let res = export_source(
            &input,
            &ExportOptions {
                strict,
                dialect,
                title,
                include_models,
                ..Default::default()
            },
        )
        .map_err(|e| e.to_string())?;
        for w in &res.warnings {
            eprintln!("{w}");
        }
        write_output(output_path.as_deref(), res.netlist.as_bytes())
    } else {
        let res = import_spice(
            &input,
            &ImportOptions {
                strict,
                title,
                verify_topology,
            },
        )
        .map_err(|e| e.to_string())?;
        for w in &res.warnings {
            eprintln!("{w}");
        }
        write_output(output_path.as_deref(), res.dsl.as_bytes())
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("schemd-spice: {e}");
            ExitCode::FAILURE
        }
    }
}
