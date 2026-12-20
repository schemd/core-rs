//! Browser ABI v1. All transfers are length-prefixed UTF-8 strings.
//! No imports, host pointers, raw slice construction, or shared memory.
use schemd_core::{Compiler, Error, Limits, Mode, Options, Palette, RenderOptions};
use std::cell::RefCell;

thread_local! {
	static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn schemd_abi() -> u32 {
	1
}

#[unsafe(no_mangle)]
pub extern "C" fn schemd_input(size: u32) -> *mut u8 {
	BUFFER.with_borrow_mut(|buf| {
		buf.clear();
		if size == 0 || size > 540_000 {
			return std::ptr::null_mut();
		}
		buf.resize(size as usize, 0);
		buf.as_mut_ptr()
	})
}

#[unsafe(no_mangle)]
pub extern "C" fn schemd_length() -> usize {
	BUFFER.with_borrow(Vec::len)
}

fn push(out: &mut Vec<u8>, text: &str) {
	out.extend_from_slice(&(text.len() as u32).to_le_bytes());
	out.extend_from_slice(text.as_bytes());
}
fn error(out: &mut Vec<u8>, e: &Error) {
	for value in [
		e.code.as_str(),
		e.subcode.as_str(),
		&e.line.to_string(),
		&e.column.unwrap_or_default().to_string(),
		&e.end_column.unwrap_or_default().to_string(),
		&e.message,
		e.hint.as_deref().unwrap_or(""),
	] {
		push(out, value)
	}
}

fn run(mut data: &[u8]) -> Option<Vec<u8>> {
	let mut field = || {
		let (n, tail) = data.split_at_checked(4)?;
		let (value, rest) = tail.split_at_checked(u32::from_le_bytes(n.try_into().ok()?) as usize)?;
		data = rest;
		std::str::from_utf8(value).ok()
	};
	let source = field()?;
	let title = field()?;
	let width = field()?.parse::<u32>().ok()?;
	let height = field()?.parse::<u32>().ok()?;
	let labels = field()?.parse().ok()?;
	let standard = field()?.parse().ok()?;
	let mode = field()?;
	let id_prefix = field()?;
	if !data.is_empty()
		|| title.encode_utf16().count() > 512
		|| source.encode_utf16().count() > 131072
		|| id_prefix.len() > 64
	{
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
			source_characters: 131072,
			wire_crossings: 4096,
			svg_output_bytes: 2 * 1024 * 1024,
			..Limits::default()
		},
	};
	let mut compiler = Compiler::default();
	let mut out = Vec::new();
	let doc = match compiler.compile_with(source, options) {
		Ok(doc) => doc,
		Err(e) => {
			push(&mut out, "error");
			let issues = compiler.diagnose(source, options);
			if issues.is_empty() {
				error(&mut out, &e)
			}
			for issue in issues.iter().take(64) {
				error(&mut out, issue)
			}
			return Some(out);
		}
	};
	let svg = match mode {
		"light" => doc.to_resvg_svg(Palette::Light),
		"dark" => doc.to_resvg_svg(Palette::Dark),
		_ => doc.render(RenderOptions {
			mode: match mode {
				"full" => Mode::Full,
				"embedded-css" => Mode::EmbeddedCss,
				"default" => Mode::Static,
				_ => return None,
			},
			id_prefix,
			..Default::default()
		}),
	};
	match svg {
		Err(e) => {
			push(&mut out, "error");
			error(&mut out, &e)
		}
		Ok(svg) => {
			push(&mut out, "ok");
			push(&mut out, &svg);
			push(&mut out, &doc.document_json());
			push(&mut out, &doc.snapshot());
			let s = doc.sheet();
			for n in [s.x, s.y, s.width, s.height] {
				push(&mut out, &n.to_string())
			}
			push(&mut out, &doc.format());
		}
	}
	Some(out)
}

#[unsafe(no_mangle)]
pub extern "C" fn schemd_compile() -> *const u8 {
	BUFFER.with_borrow_mut(|buf| {
		*buf = run(buf).unwrap_or_default();
		buf.as_ptr()
	})
}
