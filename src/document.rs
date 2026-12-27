use super::*;
use std::fmt::Write;

pub(crate) fn quote(s: &str) -> String {
    let mut q = String::with_capacity(s.len() + 2);
    q.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                q.push('\\');
                q.push(c)
            }
            '\r' => q.push_str("\\r"),
            '\t' => q.push_str("\\t"),
            '\n' => q.push_str("\\n"),
            '\u{8}' => q.push_str("\\b"),
            '\u{c}' => q.push_str("\\f"),
            '\0'..='\u{1f}' => write!(q, "\\u{:04x}", c as u32).unwrap(),
            _ => q.push(c),
        }
    }
    q.push('"');
    q
}
fn color(v: &str) -> String {
    let (k, v) = format::color(v);
    format!(r#"{{"kind":"{k}","value":{}}}"#, quote(&v))
}
fn field(out: &mut String, key: &str, val: Option<&str>) {
    if let Some(v) = val {
        write!(out, ",\"{key}\":{}", quote(v)).unwrap()
    }
}
impl Component<'_> {
    pub(crate) fn offsets(&self, side: i8) -> Vec<f64> {
        self.pins
            .iter()
            .filter(|p| p.3 == side)
            .map(|p| p.2 as f64 / 1000.)
            .collect()
    }
    fn data(&self, out: &mut String) {
        let c = self;
        let k = self.kind;
        write!(
            out,
            r#"{{"kind":"{k}","id":"{}","label":{},"x":{},"y":{},"color":{},"line":{}"#,
            c.id,
            quote(c.label),
            c.center.x,
            c.center.y,
            color(c.color),
            c.line
        )
        .unwrap();
        let raw = |key| get(&c.attrs, key);
        let has = |key| c.defaults.iter().any(|e| e.0 == key);
        let ty = c.option("type");
        let mut dimensions = false;
        let mut inset = 0.;
        match k {
            "ic" => {
                out.push_str(",\"pins\":{");
                for (i, side) in ["left", "right", "top", "bottom"].iter().enumerate() {
                    if i != 0 {
                        out.push(',')
                    }
                    let pins = raw(side)
                        .unwrap_or("")
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(quote)
                        .collect::<Vec<_>>()
                        .join(",");
                    write!(out, "\"{side}\":[{pins}]").unwrap()
                }
                out.push('}');
                dimensions = true;
                inset = 16.
            }
            "port" => {
                if let Some(w) = raw("width").filter(|w| *w != "1") {
                    write!(out, ",\"width\":{w}").unwrap()
                }
            }
            "resistor" | "inductor" | "capacitor" => {
                field(out, "passiveType", ty.filter(|v| *v != "fixed"));
                field(out, "standard", raw("standard"))
            }
            "ground" => field(out, "groundStyle", c.option("style")),
            "transistor" => field(out, "transistorType", ty),
            "diode" => field(out, "diodeType", ty),
            "transformer" => {
                field(out, "core", c.option("core"));
                field(out, "dots", c.option("dots"))
            }
            _ if c.family == Family::Digital => {
                let inputs = if k == "clock" || k == "logic" {
                    0
                } else {
                    c.count("inputs").max(1)
                };
                write!(
                    out,
                    r#","inputs":{inputs},"outputs":{}"#,
                    c.count("outputs").max(1)
                )
                .unwrap();
                if has("standard") {
                    field(out, "standard", c.option("standard"))
                } else {
                    write!(out, ",\"width\":{}", c.count("width").max(1)).unwrap();
                    dimensions = true;
                    inset = 16.;
                }
            }
            _ if c.family == Family::Quantum => {
                let turn = |out: &mut String| {
                    for key in ["orientation", "fit"] {
                        field(out, key, raw(key))
                    }
                };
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
                    let (nc, nt) = match k {
                        "cz" | "cphase" => (1, 1),
                        "toffoli" => (2, 1),
                        "swap" => (0, 2),
                        _ => (c.count("controls"), c.count("targets")),
                    };
                    write!(
                        out,
                        r#","controls":{nc},"targets":{nt},"wires":{},"width":{}"#,
                        c.count("wires").max(1),
                        c.count("width").max(1)
                    )
                    .unwrap();
                    turn(out);
                    field(out, "controlType", c.option("control").or(ty));
                    field(out, "operator", c.option("operator"))
                } else {
                    turn(out)
                }
                for key in ["parameter", "matrix", "phase"] {
                    field(out, key, raw(key))
                }
            }
            _ if c.family == Family::Uml => {
                for key in ["attributes", "operations", "details"] {
                    if has(key) {
                        let v = raw(key)
                            .unwrap_or("")
                            .split(';')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(quote)
                            .collect::<Vec<_>>()
                            .join(",");
                        write!(out, ",\"{key}\":[{v}]").unwrap()
                    }
                }
                dimensions = has("width")
            }
            _ => field(out, "variant", ty),
        }
        if dimensions {
            write!(
                out,
                r#","bodyWidth":{},"bodyHeight":{}"#,
                milli((c.half.x - inset) * 2.),
                milli((c.half.y - inset) * 2.)
            )
            .unwrap()
        }
        if matches!(c.family, Family::Digital | Family::Uml) {
            for key in ["orientation", "fit"] {
                field(out, key, raw(key))
            }
            field(out, "variant", ty);
            field(out, "stereotype", c.stereotype())
        }
        for (key, attr) in [
            ("orientation", "orientation"),
            ("fit", "fit"),
            ("labels", "labels"),
            ("labelPos", "label-pos"),
        ] {
            let done = matches!(c.family, Family::Digital | Family::Quantum);
            if !done || key.starts_with("label") {
                field(out, key, raw(attr))
            }
        }
        if raw("fit").is_some() {
            let side = |i| {
                c.offsets(i)
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            };
            if c.family == Family::Quantum {
                write!(out, ",\"rails\":[{}]", side(-1)).unwrap()
            } else {
                write!(
                    out,
                    r#","rows":{{"left":[{}],"right":[{}]}}"#,
                    side(-1),
                    side(1)
                )
                .unwrap()
            }
        }
        out.push('}')
    }
}
impl Document<'_> {
    /// Deterministic JSON representation in core property order.
    pub fn document_json(&self) -> String {
        let mut s = String::from("{\"components\":[");
        for (i, c) in self.components.iter().enumerate() {
            if i > 0 {
                s.push(',')
            }
            c.data(&mut s)
        }
        s.push_str("],\"connections\":[");
        let term = |t: Terminal<'_>| {
            format!(
                r#"{{"componentId":"{}","port":"{}"}}"#,
                self.components[t.component].id, t.port
            )
        };
        let ids = self.net_ids();
        for (i, w) in self.wires.iter().enumerate() {
            if i > 0 {
                s.push(',')
            }
            let (a, b) = w.markers();
            write!(s,r#"{{"from":{},"to":{},"color":{},"curve":"{}","markerStart":"{a}","markerEnd":"{b}","relation":"{}","dashed":{},"line":{}"#,term(w.from),term(w.to),color(w.color),w.curve_name(),w.option("relation").unwrap_or("signal"),w.dashed(),w.line).unwrap();
            field(&mut s, "label", w.label());
            field(&mut s, "signalKind", w.option("signal"));
            field(&mut s, "net", w.option("net"));
            if let Some(n) = w.option("width") {
                write!(s, ",\"width\":{n}").unwrap()
            }
            field(
                &mut s,
                "trunk",
                w.trunk
                    .map(|b| if b == Branch::Start { "from" } else { "to" }),
            );
            if let Some(n) = w.net {
                if !ids[n].is_empty() {
                    field(&mut s, "netId", Some(&ids[n]))
                }
            }
            s.push('}')
        }
        s.push(']');
        for (i, a) in self.annotations.iter().enumerate() {
            let (key, value, _) = a.quantity.setting();
            write!(
                s,
                r#"{}{{"label":{},"from":{},"to":{},"color":{},"side":"{}","quantity":"{}","{key}":"{value}","line":{}"#,
                if i == 0 { ",\"annotations\":[" } else { "," },
                quote(a.label),
                term(a.from),
                term(a.to),
                color(a.color),
                a.side,
                a.quantity.as_str(),
                a.line
            )
            .unwrap();
            if let Some(n) = a.wire {
                write!(s, ",\"connectionIndex\":{n}").unwrap()
            }
            s.push('}')
        }
        if !self.annotations.is_empty() {
            s.push(']')
        }
        if self.options.standard == Standard::Iec {
            s.push_str(",\"standard\":\"iec\"")
        }
        s.push('}');
        s
    }
}
