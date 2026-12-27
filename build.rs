// Derive both the compact standalone glyphs and the reference renderer's
// vector templates from the same checked-in geometry. No dependencies.
fn main() {
    println!("cargo:rerun-if-changed=src/art.tsv");
    if std::env::var_os("CARGO_FEATURE_SVG").is_none() {
        return;
    }
    let mut compact = Vec::new();
    let mut templates = Vec::new();
    // Read at run time. An embedded copy can be older than the file.
    let art = std::fs::read_to_string("src/art.tsv").unwrap();
    let (dict, data) = art.split_once('\n').unwrap();
    let dict = dict.trim_end_matches('\r');
    let mut data = data.to_owned();
    for (letter, word) in ('A'..='Z').zip(dict.split('\t')) {
        data = data.replace(&format!("~{letter}"), word)
    }
    for line in data.lines() {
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
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("art.rs"),format!("pub const ART:&[&str]=&{compact:?};pub const TEMPLATE:&[(&str,&str,&str)]=&{templates:?};")).unwrap();
}
