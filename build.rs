use std::{collections::HashMap, fmt::Write as _, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=src/art.tsv");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let mut pins = String::new();
    for (nm, pre, n) in [
        ("IN", "in", 64),
        ("OUT", "out", 64),
        ("CONTROL", "control", 32),
        ("TARGET", "target", 32),
    ] {
        let _ = write!(pins, "pub const {nm}_PINS:&[&str]=&[");
        for i in 1..=n {
            let _ = write!(pins, "\"{pre}{i}\",");
        }
        pins.push_str("];");
    }
    fs::write(out.join("pins.rs"), pins).unwrap();
    if std::env::var_os("CARGO_FEATURE_SVG").is_none() {
        return;
    }
    let art = fs::read_to_string("src/art.tsv").unwrap();
    let (dict, rest) = art.split_once('\n').unwrap();
    let mut data = rest.to_owned();
    for (i, w) in dict.trim_end_matches('\r').split('\t').enumerate() {
        data = data.replace(&format!("~{}", (b'A' + i as u8) as char), w);
    }
    let (mut idx, mut pool, mut rows) = (HashMap::new(), Vec::new(), Vec::new());
    let mut intern = |s: &str| {
        *idx.entry(s.to_owned()).or_insert_with(|| {
            let id = pool.len() as u16;
            pool.push(
                s.bytes()
                    .flat_map(|c| (c >= 0x80).then_some(0xFF).into_iter().chain([c]))
                    .collect::<Vec<_>>(),
            );
            id
        })
    };
    intern("");
    for line in data.lines() {
        let mut f = line.split('\t');
        rows.push((
            intern(f.next().unwrap()),
            intern(f.next().unwrap()),
            intern(f.next().unwrap()),
        ));
    }
    let mut pairs = Vec::new();
    let mut counts = vec![0u32; 65536];
    for tok in 0x80u8..=0xFE {
        counts.fill(0);
        let (mut best, mut max) = ([0, 0], 0);
        for s in &pool {
            let mut i = 0;
            while i + 1 < s.len() {
                if s[i] == 0xFF || s[i + 1] == 0xFF {
                    i += if s[i] == 0xFF { 2 } else { 3 };
                } else {
                    let key = [s[i], s[i + 1]];
                    let n = &mut counts[u16::from_be_bytes(key) as usize];
                    *n += 1;
                    if *n > max || *n == max && key < best {
                        (best, max) = (key, *n);
                    }
                    i += 1;
                }
            }
        }
        if max < 4 {
            break;
        }
        pairs.push((best[0], best[1]));
        for s in &mut pool {
            let (mut dst, mut i) = (0, 0);
            while i < s.len() {
                if s[i] == 0xFF {
                    s[dst] = 0xFF;
                    dst += 1;
                    i += 1;
                } else if s[i..].starts_with(&best) {
                    i += 1;
                    s[i] = tok;
                }
                s[dst] = s[i];
                dst += 1;
                i += 1;
            }
            s.truncate(dst);
        }
    }
    let (mut blob, mut offs) = (Vec::new(), Vec::with_capacity(pool.len() + 1));
    for s in &pool {
        offs.push(blob.len() as u16);
        blob.extend_from_slice(s);
    }
    offs.push(blob.len() as u16);
    fs::write(
        out.join("art.rs"),
        format!("pub const ART_PAIR:&[(u8,u8)]=&{pairs:?};pub const ART_BLOB:&[u8]=&{blob:?};pub const ART_OFFS:&[u16]=&{offs:?};pub const ART_ROWS:&[(u16,u16,u16)]=&{rows:?};"),
    ).unwrap();
}
