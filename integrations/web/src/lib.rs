//! Browser ABI v1. All transfers are length-prefixed UTF-8 strings.
//! No imports, host pointers, raw slice construction, or shared memory.
use schemd_core::{
    Code, Compiler, Error, Limits, Mode, Options, Palette, RenderOptions, Subcode, format_number,
};
use std::cell::RefCell;

const MAX_INPUT_BYTES: u32 = 540_000;
const MAX_OUTPUT_BYTES: usize = 8 * 1024 * 1024;
const BUFFER_RETAIN_BYTES: usize = 65_536;

struct State {
    buf: Vec<u8>,
    ready: bool,
}

impl State {
    const fn new() -> Self {
        Self {
            buf: Vec::new(),
            ready: false,
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State::new()) };
}

#[derive(Clone, Copy)]
enum OutputMode {
    Static,
    EmbeddedCss,
    Full,
    Light,
    Dark,
}

impl OutputMode {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "default" => Some(Self::Static),
            "embedded-css" => Some(Self::EmbeddedCss),
            "full" => Some(Self::Full),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn schemd_abi() -> u32 {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn schemd_input(size: u32) -> *mut u8 {
    STATE.with_borrow_mut(|state| {
        state.ready = false;
        state.buf.clear();
        if size == 0 || size > MAX_INPUT_BYTES {
            if state.buf.capacity() > BUFFER_RETAIN_BYTES {
                state.buf.shrink_to(0);
            }
            return std::ptr::null_mut();
        }
        let target = size as usize;
        if state.buf.capacity() > BUFFER_RETAIN_BYTES && state.buf.capacity() > target * 2 {
            state.buf = Vec::with_capacity(target);
        }
        state.buf.resize(target, 0);
        state.ready = true;
        state.buf.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn schemd_length() -> u32 {
    STATE.with_borrow(|state| u32::try_from(state.buf.len()).unwrap_or(0))
}

fn push(out: &mut Vec<u8>, text: &str) -> Option<()> {
    let len = u32::try_from(text.len()).ok()?;
    let next = out.len().checked_add(4)?.checked_add(text.len())?;
    if next > MAX_OUTPUT_BYTES {
        return None;
    }
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(text.as_bytes());
    Some(())
}

fn push_error(out: &mut Vec<u8>, e: &Error) -> Option<()> {
    for value in [
        e.code.as_str(),
        e.subcode.as_str(),
        &e.line.to_string(),
        &e.column.unwrap_or_default().to_string(),
        &e.end_column.unwrap_or_default().to_string(),
        &e.message,
        e.hint.as_deref().unwrap_or(""),
    ] {
        push(out, value)?;
    }
    Some(())
}

fn single_error_frame(e: &Error) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = push(&mut out, "error");
    let _ = push_error(&mut out, e);
    out
}

fn run(mut data: &[u8]) -> Option<Vec<u8>> {
    let mut field = || {
        let (n, tail) = data.split_at_checked(4)?;
        let (value, rest) =
            tail.split_at_checked(u32::from_le_bytes(n.try_into().ok()?) as usize)?;
        data = rest;
        std::str::from_utf8(value).ok()
    };
    let source = field()?;
    let title = field()?;
    let width = field()?.parse::<u32>().ok()?;
    let height = field()?.parse::<u32>().ok()?;
    let labels = field()?.parse().ok()?;
    let standard = field()?.parse().ok()?;
    let mode = OutputMode::parse(field()?)?;
    let id_prefix = field()?;
    if !data.is_empty() || id_prefix.len() > 64 {
        return None;
    }
    let bounds = match (width, height) {
        (0, 0) => None,
        (64..=4096, 64..=4096) => Some((width, height)),
        _ => return None,
    };
    let options = Options {
        title,
        bounds,
        labels,
        standard,
        limits: Limits {
            components: 1024,
            connections: 4096,
            placement_depth: 32,
            source_characters: 131_072,
            wire_crossings: 4096,
            svg_output_bytes: 2 * 1024 * 1024,
            work: 1_000_000,
            terminals: 16_384,
            annotations: 512,
        },
    };
    let mut compiler = Compiler::default();
    let mut out = Vec::new();
    let doc = match compiler.compile_with(source, options) {
        Ok(doc) => doc,
        Err(e) => {
            push(&mut out, "error")?;
            let multi = matches!(e.code, Code::Syntax | Code::Option | Code::Reference)
                && !source.contains("subcircuit");
            if multi {
                let issues = compiler.diagnose(source, options);
                if issues.is_empty() {
                    let _ = push_error(&mut out, &e);
                } else {
                    for issue in issues.iter().take(64) {
                        if push_error(&mut out, issue).is_none() {
                            break;
                        }
                    }
                }
            } else {
                let _ = push_error(&mut out, &e);
            }
            return Some(out);
        }
    };
    let svg = match mode {
        OutputMode::Light => doc.to_resvg_svg(Palette::Light),
        OutputMode::Dark => doc.to_resvg_svg(Palette::Dark),
        OutputMode::Static => doc.render(RenderOptions {
            mode: Mode::Static,
            id_prefix,
            ..Default::default()
        }),
        OutputMode::EmbeddedCss => doc.render(RenderOptions {
            mode: Mode::EmbeddedCss,
            id_prefix,
            ..Default::default()
        }),
        OutputMode::Full => doc.render(RenderOptions {
            mode: Mode::Full,
            id_prefix,
            ..Default::default()
        }),
    };
    match svg {
        Err(e) => {
            push(&mut out, "error")?;
            let _ = push_error(&mut out, &e);
            Some(out)
        }
        Ok(svg) => {
            let ok = (|| -> Option<()> {
                push(&mut out, "ok")?;
                push(&mut out, &svg)?;
                push(&mut out, &doc.document_json())?;
                push(&mut out, &doc.snapshot())?;
                let s = doc.sheet();
                for n in [s.x, s.y, s.width, s.height] {
                    push(&mut out, &format_number(n))?;
                }
                push(&mut out, &doc.format())?;
                Some(())
            })();
            if ok.is_some() {
                Some(out)
            } else {
                Some(single_error_frame(
                    &Error::new(Code::Limit, 1, "response frame byte limit")
                        .with_subcode(Subcode::SvgByteLimit),
                ))
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn schemd_compile() -> *const u8 {
    STATE.with_borrow_mut(|state| {
        if !state.ready {
            state.buf.clear();
            return std::ptr::null();
        }
        state.ready = false;
        let input = std::mem::take(&mut state.buf);
        state.buf = run(&input).unwrap_or_default();
        if state.buf.is_empty() {
            std::ptr::null()
        } else {
            state.buf.as_ptr()
        }
    })
}
