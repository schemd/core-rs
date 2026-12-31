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
    for tok in 0x80u8..=0xFE {
        let mut cnt = HashMap::<(u8, u8), usize>::new();
        for s in &pool {
            let mut i = 0;
            while i + 1 < s.len() {
                if s[i] == 0xFF || s[i + 1] == 0xFF {
                    i += if s[i] == 0xFF { 2 } else { 3 };
                } else {
                    *cnt.entry((s[i], s[i + 1])).or_default() += 1;
                    i += 1;
                }
            }
        }
        let Some((&best, _)) = cnt
            .iter()
            .max_by(|(a, x), (b, y)| x.cmp(y).then(b.cmp(a)))
            .filter(|&(_, &f)| f >= 4)
        else {
            break;
        };
        pairs.push(best);
        for s in &mut pool {
            let (mut dst, mut i) = (Vec::with_capacity(s.len()), 0);
            while i < s.len() {
                if s[i] == 0xFF && i + 1 < s.len() {
                    dst.extend_from_slice(&s[i..i + 2]);
                    i += 2;
                } else if i + 1 < s.len() && (s[i], s[i + 1]) == best {
                    dst.push(tok);
                    i += 2;
                } else {
                    dst.push(s[i]);
                    i += 1;
                }
            }
            *s = dst;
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
