//! A stdin/stdout filter. Avoid side effects on invalid input.
use schemd_core::{Compiler, Options, parse_fence};
use std::io::{self, Read, Write};
use std::process::ExitCode;
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut check = false;
    let mut info = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--check" => check = true,
            "--fence" => info = Some(args.next().ok_or("expected Markdown info string")?),
            "-h" | "--help" => {
                println!(
                    "schemd [--check] [--fence 'schemd bounds=\"auto\"'] < source.schemd > drawing.svg"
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
            _ => return Err(format!("unexpected argument {arg}").into()),
        }
    }
    let opts = info
        .as_deref()
        .map(parse_fence)
        .transpose()?
        .unwrap_or_default();
    let mut input = String::new();
    let max = Options::default().limits.source_characters * 3;
    io::stdin()
        .lock()
        .take(max as u64 + 1)
        .read_to_string(&mut input)?;
    if input.len() > max {
        return Err("input too long".into());
    }
    let mut compiler = Compiler::default();
    let doc = compiler.compile_with(&input, opts)?;
    if !check {
        io::stdout().lock().write_all(doc.to_svg()?.as_bytes())?
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("schemd: {e}");
            ExitCode::FAILURE
        }
    }
}
