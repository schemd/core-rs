// Decode the generated data from tools/sync.mjs once, at compile time.
// The package contains no build dependencies. Only typed literals enter Rust.
use std::fmt::Write;

fn unpack(mut bytes: &[u8]) -> String {
	let mut out = Vec::new();
	while let Some((&header, rest)) = bytes.split_first() {
		let n = usize::from(header & 127);
		if header < 128 {
			out.extend_from_slice(&rest[..n]);
			bytes = &rest[n..];
		} else {
			let distance = usize::from(u16::from_le_bytes([rest[0], rest[1]]));
			for _ in 0..n {
				out.push(out[out.len() - distance])
			}
			bytes = &rest[2..];
		}
	}
	String::from_utf8(out).unwrap()
}

fn pairs(s: &str, pins: bool) -> String {
	let mut list = String::from("&[");
	for item in s.split(',').filter(|v| !v.is_empty()) {
		let (key, value) = item.split_once(':').unwrap();
		if pins {
			let mut nums = value.split(':').map(|s| s.parse::<i32>().unwrap());
			let [x, y, nx, ny] = std::array::from_fn(|_| nums.next().unwrap());
			write!(list, "Pin({key:?},{x},{y},{nx},{ny}),").unwrap()
		} else {
			write!(list, "({key:?},{value:?}),").unwrap()
		}
	}
	list.push(']');
	list
}
fn main() {
	println!("cargo:rerun-if-changed=src/symbols.dat");
	let raw = unpack(include_bytes!("src/symbols.dat"));
	let mut rows = raw.lines();
	let mut code = String::from("pub static VARIANTS:&[Variant]=&[\n");
	for line in rows.by_ref().take_while(|s| !s.is_empty()) {
		let columns: Vec<_> = line.split('\t').collect();
		let [conditions, w, h, pins, aliases, extra] = columns[..] else { panic!("invalid variant") };
		writeln!(
			code,
			"variant({},({},{}),{},{},{}),",
			pairs(conditions, false),
			w.parse::<i32>().unwrap(),
			h.parse::<i32>().unwrap(),
			pairs(pins, true),
			pairs(aliases, false),
			pairs(extra, true)
		)
		.unwrap()
	}
	code.push_str("];\n");
	let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("registry.rs");
	if std::env::var_os("CARGO_FEATURE_SVG").is_none() {
		return std::fs::write(out, code).unwrap();
	}
	for name in ["PAINT", "STYLE", "MARKUP"] {
		let values: Vec<_> = rows.next().unwrap().split('\t').collect();
		writeln!(code, "pub const {name}:&[&str]=&{values:?};").unwrap()
	}
	let mut compact = Vec::new();
	let mut templates = Vec::new();
	for line in rows {
		let mut fields = line.split('\t');
		let key = fields.next().unwrap();
		let vector = fields.next().unwrap();
		let inner = fields.next().unwrap();
		templates.push((key, vector, inner));
		let mut s = format!("{vector}{inner}")
			.replace(" @0", "")
			.replace(" @1", " fill=\"currentColor\" stroke=\"none\"")
			.replace(" @2", " fill=\"currentColor\"")
			.replace(" @3", "")
			.replace(" />", "/>");
		while let Some(i) = s.find(" class=\"") {
			let j = s[i + 8..].find('"').unwrap() + i + 9;
			s.replace_range(i..j, "");
		}
		compact.push(s);
	}
	write!(code, "pub const ART:&[&str]=&{compact:?};pub const TEMPLATE:&[(&str,&str,&str)]=&{templates:?};").unwrap();
	std::fs::write(out, code).unwrap()
}
