//! mdBook preprocessor that renders fenced `` ```schemd `` code blocks
//! into self-contained SVGs at documentation build time using `schemd-core`.

use schemd_core::{Compiler, Mode, RenderOptions, parse_fence};
use serde_json::Value;
use std::io::{self, Read, Write};
use std::process::ExitCode;

fn transform_markdown(input: &str, compiler: &mut Compiler) -> Result<String, String> {
    let mut out = String::with_capacity(input.len());
    let mut lines = input.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            let info = rest.trim();
            if info == "schemd"
                || info.starts_with("schemd ")
                || info == "schematic"
                || info.starts_with("schematic ")
            {
                let mut block = String::new();
                for inner in lines.by_ref() {
                    if inner.trim() == "```" {
                        break;
                    }
                    block.push_str(inner);
                    block.push('\n');
                }
                let opts = parse_fence(info).map_err(|e| e.to_string())?;
                let doc = compiler
                    .compile_with(&block, opts)
                    .map_err(|e| e.render_report(&block))?;
                let svg = doc
                    .render(RenderOptions {
                        mode: Mode::EmbeddedCss,
                        standalone: false,
                        ..Default::default()
                    })
                    .map_err(|e| e.render_report(&block))?;
                out.push_str(&svg);
                out.push('\n');
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    Ok(out)
}

fn walk_items(items: &mut [Value], compiler: &mut Compiler) -> Result<(), String> {
    for item in items {
        if let Some(chapter) = item.get_mut("Chapter") {
            if let Some(content) = chapter.get("content").and_then(Value::as_str) {
                if content.contains("```schemd") || content.contains("```schematic") {
                    let rendered = transform_markdown(content, compiler)?;
                    chapter["content"] = Value::String(rendered);
                }
            }
            if let Some(sub) = chapter.get_mut("sub_items").and_then(Value::as_array_mut) {
                walk_items(sub, compiler)?;
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "supports" {
        return if args[2] == "html" {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }

    let mut stdin = String::new();
    if let Err(e) = io::stdin().read_to_string(&mut stdin) {
        eprintln!("mdbook-schemd: failed to read stdin: {e}");
        return ExitCode::FAILURE;
    }

    let mut payload: Value = match serde_json::from_str(&stdin) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("mdbook-schemd: invalid JSON from mdbook: {e}");
            return ExitCode::FAILURE;
        }
    };

    let Some(book) = payload.as_array_mut().and_then(|a| a.get_mut(1)) else {
        eprintln!("mdbook-schemd: expected [context, book] tuple");
        return ExitCode::FAILURE;
    };

    let mut compiler = Compiler::default();
    if let Some(sections) = book.get_mut("sections").and_then(Value::as_array_mut) {
        if let Err(e) = walk_items(sections, &mut compiler) {
            eprintln!("mdbook-schemd:\n{e}");
            return ExitCode::FAILURE;
        }
    }

    let out = match serde_json::to_string(book) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("mdbook-schemd: failed to serialize book: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = io::stdout().write_all(out.as_bytes()) {
        eprintln!("mdbook-schemd: failed to write stdout: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
