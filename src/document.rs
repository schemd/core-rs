use super::*;
use math::Num as N;
use std::fmt::Write;

#[inline(never)]
pub(crate) fn write_quote(out: &mut dyn Write, s: &str) -> fmt::Result {
    out.write_char('"')?;
    if s.bytes().all(|b| b >= 0x20 && b != b'"' && b != b'\\') {
        out.write_str(s)?;
        return out.write_char('"');
    }
    let mut start = 0;
    for (i, c) in s.char_indices() {
        let esc = match c {
            '"' => "\\\"",
            '\\' => "\\\\",
            '\r' => "\\r",
            '\t' => "\\t",
            '\n' => "\\n",
            '\u{8}' => "\\b",
            '\u{c}' => "\\f",
            '\0'..='\u{1f}' => {
                out.write_str(&s[start..i])?;
                write!(out, "\\u{:04x}", c as u32)?;
                start = i + c.len_utf8();
                continue;
            }
            _ => continue,
        };
        out.write_str(&s[start..i])?;
        out.write_str(esc)?;
        start = i + c.len_utf8();
    }
    out.write_str(&s[start..])?;
    out.write_char('"')
}

pub(crate) struct Q<'a>(pub &'a str);
impl fmt::Display for Q<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_quote(f, self.0)
    }
}

struct Col<'a>(&'a str);
impl fmt::Display for Col<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (k, v) = format::color_cow(self.0);
        write!(f, r#"{{"kind":"{k}","value":{}}}"#, Q(&v))
    }
}

fn field(out: &mut dyn Write, key: &str, val: Option<&str>) -> fmt::Result {
    match val {
        Some(v) => write!(out, ",\"{key}\":{}", Q(v)),
        None => Ok(()),
    }
}

fn write_list(out: &mut dyn Write, raw: Option<&str>, sep: char) -> fmt::Result {
    for (j, item) in raw
        .unwrap_or("")
        .split(sep)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .enumerate()
    {
        if j != 0 {
            out.write_char(',')?;
        }
        write_quote(out, item)?;
    }
    Ok(())
}

impl Component<'_> {
    #[cfg(feature = "svg")]
    pub(crate) fn offsets(&self, side: i8) -> Vec<f64> {
        self.pins
            .iter()
            .filter(|p| p.3 == side)
            .map(|p| p.2 as f64 / 1000.)
            .collect()
    }
    #[inline(never)]
    fn write_data(&self, out: &mut dyn Write) -> fmt::Result {
        let (c, k) = (self, self.kind);
        write!(
            out,
            r#"{{"kind":"{k}","id":"{}","label":{},"x":{},"y":{},"color":{},"line":{}"#,
            c.id,
            Q(c.label),
            N(c.center.x),
            N(c.center.y),
            Col(c.color),
            c.line
        )?;
        let raw = |key| get(&c.attrs, key);
        let ty = c.option("type");
        let (mut dimensions, mut inset) = (false, 0.);
        match k {
            "ic" => {
                out.write_str(",\"pins\":{")?;
                for (i, side) in ["left", "right", "top", "bottom"].iter().enumerate() {
                    write!(out, "{}\"{side}\":[", if i != 0 { "," } else { "" })?;
                    write_list(out, raw(side), ',')?;
                    out.write_char(']')?;
                }
                out.write_char('}')?;
                (dimensions, inset) = (true, 16.);
            }
            "port" => {
                if let Some(w) = raw("width").filter(|w| *w != "1") {
                    write!(out, ",\"width\":{w}")?;
                }
            }
            "resistor" | "inductor" | "capacitor" => {
                field(out, "passiveType", ty.filter(|v| *v != "fixed"))?;
                field(out, "standard", raw("standard"))?;
            }
            "ground" => field(out, "groundStyle", c.option("style"))?,
            "transistor" => {
                field(out, "transistorType", ty)?;
                field(out, "enclosure", raw("enclosure").filter(|v| *v == "none"))?;
            }
            "diode" => field(out, "diodeType", ty)?,
            "transformer" => {
                field(out, "core", c.option("core"))?;
                field(out, "dots", c.option("dots"))?;
            }
            _ if c.family == Family::Digital => {
                let inputs = if matches!(k, "clock" | "logic") {
                    0
                } else {
                    c.count("inputs").max(1)
                };
                write!(
                    out,
                    r#","inputs":{inputs},"outputs":{}"#,
                    c.count("outputs").max(1)
                )?;
                if c.has("standard") {
                    field(out, "standard", c.option("standard"))?;
                } else {
                    write!(out, ",\"width\":{}", c.count("width").max(1))?;
                    (dimensions, inset) = (true, 16.);
                }
            }
            _ if c.family == Family::Quantum => {
                if matches!(
                    k,
                    "measure"
                        | "reset"
                        | "prepare"
                        | "swap"
                        | "cz"
                        | "cphase"
                        | "toffoli"
                        | "barrier"
                        | "delay"
                        | "classical-bit"
                        | "classical-register"
                        | "control"
                        | "controlled"
                ) {
                    write!(
                        out,
                        r#","controls":{},"targets":{},"wires":{},"width":{}"#,
                        c.count("controls"),
                        c.count("targets"),
                        c.count("wires").max(1),
                        c.count("width").max(1)
                    )?;
                    for key in ["orientation", "fit"] {
                        field(out, key, raw(key))?;
                    }
                    field(out, "controlType", c.option("control").or(ty))?;
                    field(out, "operator", c.option("operator"))?;
                } else {
                    for key in ["orientation", "fit"] {
                        field(out, key, raw(key))?;
                    }
                }
                for key in ["parameter", "matrix", "phase"] {
                    field(out, key, raw(key))?;
                }
            }
            _ if c.family == Family::Uml => {
                for key in ["attributes", "operations", "details"] {
                    if c.has(key) {
                        write!(out, ",\"{key}\":[")?;
                        write_list(out, raw(key), ';')?;
                        out.write_char(']')?;
                    }
                }
                dimensions = c.has("width");
            }
            _ => field(out, "variant", ty)?,
        }
        if dimensions {
            let [w, h] = [c.half.x, c.half.y].map(|v| match c.family {
                Family::Uml => v * 2.,
                _ => milli((v - inset) * 2.),
            });
            write!(out, r#","bodyWidth":{w},"bodyHeight":{h}"#)?;
        }
        if matches!(c.family, Family::Digital | Family::Uml) {
            for key in ["orientation", "fit"] {
                field(out, key, raw(key))?;
            }
            field(out, "variant", ty)?;
            field(out, "stereotype", c.stereotype())?;
        }
        for (key, attr) in [
            ("orientation", "orientation"),
            ("fit", "fit"),
            ("labels", "labels"),
            ("labelPos", "label-pos"),
        ] {
            if !matches!(c.family, Family::Digital | Family::Quantum) || key.starts_with("label") {
                field(out, key, raw(attr))?;
            }
        }
        if c.fitted {
            let write_side = |out: &mut dyn Write, side: i8| -> fmt::Result {
                for (j, p) in c.pins.iter().filter(|p| p.3 == side).enumerate() {
                    write!(
                        out,
                        "{}{}",
                        if j != 0 { "," } else { "" },
                        N(p.2 as f64 / 1000.)
                    )?;
                }
                Ok(())
            };
            if c.family == Family::Quantum {
                out.write_str(",\"rails\":[")?;
                write_side(out, -1)?;
                out.write_char(']')?;
            } else {
                out.write_str(r#","rows":{"left":["#)?;
                write_side(out, -1)?;
                out.write_str(r#"],"right":["#)?;
                write_side(out, 1)?;
                out.write_str("]}")?;
            }
        }
        out.write_char('}')
    }
}
impl Document<'_> {
    #[inline(never)]
    pub(crate) fn write_json(&self, s: &mut dyn Write) -> fmt::Result {
        s.write_str("{\"components\":[")?;
        for (i, c) in self.components.iter().enumerate() {
            if i > 0 {
                s.write_char(',')?;
            }
            c.write_data(s)?;
        }
        s.write_str("],\"connections\":[")?;
        let term = |s: &mut dyn Write, t: Terminal<'_>| {
            write!(
                s,
                r#"{{"componentId":"{}","port":"{}"}}"#,
                self.components[t.component].id, t.port
            )
        };
        let ids = self.net_ids();
        for (i, w) in self.wires.iter().enumerate() {
            if i > 0 {
                s.write_char(',')?;
            }
            let (a, b) = w.markers();
            s.write_str(r#"{"from":"#)?;
            term(s, w.from)?;
            s.write_str(r#","to":"#)?;
            term(s, w.to)?;
            write!(
                s,
                r#","color":{},"curve":"{}","markerStart":"{a}","markerEnd":"{b}","relation":"{}","dashed":{},"line":{}"#,
                Col(w.color),
                w.curve_name(),
                w.option("relation").unwrap_or("signal"),
                w.dashed(),
                w.line
            )?;
            field(s, "label", w.label())?;
            field(s, "signalKind", w.option("signal"))?;
            field(s, "net", w.option("net"))?;
            if let Some(n) = w.option("width") {
                write!(s, ",\"width\":{n}")?;
            }
            field(
                s,
                "trunk",
                w.trunk
                    .map(|b| if b == Branch::Start { "from" } else { "to" }),
            )?;
            if let Some(n) = w.net.filter(|&n| !ids[n].is_empty()) {
                field(s, "netId", Some(&ids[n]))?;
            }
            s.write_char('}')?;
        }
        s.write_char(']')?;
        for (i, a) in self.annotations.iter().enumerate() {
            let (key, value, _) = a.quantity.setting();
            write!(
                s,
                r#"{}{{"label":{},"from":"#,
                if i == 0 { ",\"annotations\":[" } else { "," },
                Q(a.label)
            )?;
            term(s, a.from)?;
            s.write_str(r#","to":"#)?;
            term(s, a.to)?;
            write!(
                s,
                r#","color":{},"side":"{}","quantity":"{}","{key}":"{value}","line":{}"#,
                Col(a.color),
                a.side,
                a.quantity.as_str(),
                a.line
            )?;
            if let Some(n) = a.wire {
                write!(s, ",\"connectionIndex\":{n}")?;
            }
            s.write_char('}')?;
        }
        if !self.annotations.is_empty() {
            s.write_char(']')?;
        }
        if self.options.standard == Standard::Iec {
            s.write_str(",\"standard\":\"iec\"")?;
        }
        s.write_char('}')
    }
    /// Deterministic JSON representation in core property order.
    pub fn document_json(&self) -> String {
        let mut s =
            String::with_capacity(self.components.len() * 128 + self.wires.len() * 160 + 64);
        self.write_json(&mut s).unwrap();
        s
    }
}
