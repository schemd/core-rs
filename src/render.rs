use super::*;
#[path = "traces.rs"]
mod traces;
use document::quote;
use generated::{MARKERS, PAINT};
use shape::Pen;
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};
/// Output mode matching `@schemd/core`'s SVG renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Minimal static `<figure>` / `<svg>` relying on external theme tokens.
    #[default]
    Static,
    /// Includes an embedded `<style>` block defining default theme variables.
    EmbeddedCss,
    /// Full semantic mode with `data-*` attributes and embedded source metadata for recovery.
    Full,
}
/// Options controlling `@schemd/core`-compatible SVG figure rendering.
#[derive(Debug, Clone, Copy)]
pub struct RenderOptions<'a> {
    /// Output rendering mode (`Static`, `EmbeddedCss`, or `Full`).
    pub mode: Mode,
    /// Emit a bare `<svg>` root instead of wrapping it in a `<figure>` container.
    pub standalone: bool,
    /// Optional prefix prepended to generated marker/title IDs.
    pub id_prefix: &'a str,
    /// Optional accessible `<desc>` override.
    pub description: Option<&'a str>,
    /// Emit `data-node-*` hooks in [`Mode::Full`].
    pub nodes: bool,
    /// Emit `data-port-*` hooks in [`Mode::Full`].
    pub ports: bool,
    /// Emit `data-wire-*` hooks in [`Mode::Full`].
    pub wires: bool,
    /// Optional explicit concrete palette override.
    pub palette: Option<Palette<'a>>,
}
impl Default for RenderOptions<'_> {
    fn default() -> Self {
        Self {
            mode: Mode::Static,
            standalone: false,
            id_prefix: "",
            description: None,
            nodes: true,
            ports: true,
            wires: true,
            palette: None,
        }
    }
}
fn fit_text(s: &str, size: f64, w: f64) -> String {
    if text_width(s, size, false) > w {
        format!(
            r#" textLength="{}" lengthAdjust="spacingAndGlyphs""#,
            w.floor().max(1.)
        )
    } else {
        String::new()
    }
}
fn xml(s: &str) -> String {
    let mut out = String::new();
    svg::escaped(&mut out, s).unwrap();
    out
}
fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}
fn hash(s: &str) -> String {
    let mut n = s.encode_utf16().fold(2166136261u32, |v, ch| {
        (v ^ u32::from(ch)).wrapping_mul(16777619)
    });
    let mut buf = Vec::new();
    loop {
        buf.push(char::from_digit(n % 36, 36).unwrap());
        n /= 36;
        if n == 0 {
            break;
        }
    }
    buf.into_iter().rev().collect()
}
/// Author text inside a template, kept apart from its placeholders until `expand` is done.
fn math(s: &str) -> String {
    render_math_label(s)
        .replace('@', "\u{1}")
        .replace("VAL", "\u{2}")
}
/// A gate is painted in place. The other shapes are shared symbols.
const GATE: Pen = Pen {
    line: " @3",
    solid: "",
    text: r#" class="schematic-gate-symbol""#,
    end: " />",
};
const BLOCK: Pen = Pen {
    line: " @0",
    solid: " @1",
    ..GATE
};
const TEXT: &str = r#"fill="currentColor" stroke="none""#;
impl RenderOptions<'_> {
    fn paint(&self, s: &str, extra: &str) -> String {
        let (k, v) = format::color(s);
        let cls = match k {
            "alias" => format!("alias schematic-color--{v}"),
            "css" => "custom".into(),
            _ => v.clone(),
        };
        let mut out = format!("class=\"schematic-token schematic-token--{cls}");
        if !extra.is_empty() {
            write!(out, " {extra}").unwrap()
        }
        out.push('"');
        if extra.contains("schematic-node-fill") {
            out.push_str(" fill=\"currentColor\"")
        }
        if let Some(pal) = self.palette {
            if let Some(col) = if k == "css" {
                Some(v.as_str())
            } else {
                pal.get(&v).or_else(|| pal.get("ink"))
            } {
                write!(out, " color=\"{}\"", xml(col)).unwrap()
            }
        } else if k != "token" {
            let color = if k == "css" {
                xml(&v)
            } else {
                format!("var(--schematic-color-{v},var(--schematic-vector-fallback,currentColor))")
            };
            write!(out, " style=\"color:{color};--schematic-vector:{color}\"").unwrap()
        }
        out
    }
    fn expand(&self, s: &str, c: &Component<'_>) -> String {
        let mut out = s.replace(
            r#"class="schematic-token schematic-token--blue schematic-gate-symbol""#,
            &self.paint(c.color, "schematic-gate-symbol"),
        );
        for (i, tag) in ["@0", "@1", "@2", "@3"].iter().enumerate() {
            if out.contains(tag) {
                let value = if i < 2 {
                    if self.palette.is_some() {
                        PAINT[i].split(" style=").next().unwrap()
                    } else {
                        PAINT[i]
                    }
                } else {
                    &self.paint(c.color, if i == 2 { "schematic-node-fill" } else { "" })
                };
                out = out.replace(tag, value)
            }
        }
        if c.family == Family::Quantum && out.contains(r#"font-size="14">VAL<"#) {
            let fit = fit_text(c.label, 14., c.gate_width() - 12.);
            out = out.replace(">VAL<", &format!("{fit}>VAL<"))
        }
        if out.contains(">VAL<") {
            out = out.replace(">VAL<", &format!(">{}<", render_math_label(c.label)))
        }
        if out.contains(['\u{1}', '\u{2}']) {
            out = out.replace('\u{1}', "@").replace('\u{2}', "VAL")
        }
        out
    }
}
fn glow(id: &str, p: &str) -> String {
    format!(
        r##"<use class="schematic-glow-layer" href="#{id}" filter="url(#{p}-schematic-glow-filter)" aria-hidden="true" pointer-events="none" />"##
    )
}
impl Component<'_> {
    fn metadata(&self) -> String {
        let mut v = Vec::new();
        let opt = |k| self.option(k).unwrap_or("");
        let mut push = |k| {
            if !opt(k).is_empty() {
                v.push(opt(k).to_owned())
            }
        };
        match self.kind {
            "ic" => return format!("{} pins", self.pins.len()),
            "transformer" => {
                push("core");
                if opt("dots") != "none" {
                    v.push(format!("{} dots", opt("dots")))
                }
            }
            "ground" => push("style"),
            _ if self.family == Family::Uml => (),
            _ if self.family == Family::Quantum => {
                push("operator");
                push("control");
                for key in ["controls", "targets"] {
                    if self.count(key) > 0 {
                        v.push(format!("{} {key}", self.count(key)))
                    }
                }
                v.extend(self.details().map(String::from));
            }
            _ => push("type"),
        }
        if matches!(self.family, Family::Digital | Family::Quantum) && self.count("width") > 1 {
            v.push(format!("{} bit", self.count("width")))
        }
        v.join(", ")
    }
    fn template(&self) -> (String, String, String) {
        let (key, vector, inner) = generated::TEMPLATE[self.variant];
        let (x, y) = (self.half.x, self.half.y);
        if self.kind == "ic" {
            let (w, h) = (x - 16., y - 16.);
            let mut out = format!(
                r#"<rect @3 x="{}" y="{}" width="{}" height="{}" rx="3" />"#,
                -w,
                -h,
                w * 2.,
                h * 2.
            );
            for &Pin(name, px, py, n, m) in self.pins.iter() {
                let (a, b) = (px as f64 / 1000., py as f64 / 1000.);
                let (path, tx, ty, anchor, trans) = match n {
                    -1 => (
                        format!("M {a} {b} H {}", -w),
                        5. - w,
                        b + 3.,
                        "start",
                        String::new(),
                    ),
                    1 => (
                        format!("M {w} {b} H {a}"),
                        w - 5.,
                        b + 3.,
                        "end",
                        String::new(),
                    ),
                    _ => {
                        let z = f64::from(m) * (h - 5.);
                        (
                            if m < 0 {
                                format!("M {a} {b} V {}", -h)
                            } else {
                                format!("M {a} {h} V {b}")
                            },
                            a,
                            z,
                            "start",
                            format!(
                                r#" transform="rotate({} {a} {z})""#,
                                if m < 0 { 90 } else { -90 }
                            ),
                        )
                    }
                };
                let fit = fit_text(name, 10., if n == 0 { h - 10. } else { w - 10. });
                let shown = if name == "VAL" { "\u{2}" } else { name };
                write!(out,r#"<path @3 d="{path}" /><text class="schematic-pin-label" {TEXT} x="{tx}" y="{}" text-anchor="{anchor}" font-size="10"{fit}{trans}>{shown}</text>"#,milli(ty)).unwrap()
            }
            let fit = fit_text(self.label, 12., 2. * w - 12.);
            return (
                String::new(),
                out,
                format!(
                    r#"<text class="schematic-gate-symbol" {TEXT} x="0" y="4" text-anchor="middle" font-size="12"{fit}>VAL</text>"#
                ),
            );
        }
        let gate = self.family == Family::Digital && self.option("standard").is_some();
        if let Some((key, vector)) = self.shape(if gate { &GATE } else { &BLOCK }) {
            let inner = match self.option("operator") {
                Some(v) => format!(
                    r#"<text class="schematic-token schematic-token--blue schematic-gate-symbol" {TEXT} x="0" y="4" text-anchor="middle" font-size="11">{}</text>"#,
                    math(v)
                ),
                None => inner.into(),
            };
            return (key, vector, inner);
        }
        if key.starts_with("quantum-shell") && self.details().next().is_some() {
            let width = self.gate_width();
            let (w, x) = (milli(width / 2.), milli(width / 2. + 23.));
            let height = y * 2.;
            let shell = format!(
                r#"<rect @0 x="-{w}" y="-{y}" width="{}" height="{height}" rx="3" /><path @0 d="M -{x} 0 H -{w} M {w} 0 H {x}" />"#,
                milli(width)
            );
            let mut yy = 4. - 7.5 * self.details().count() as f64;
            let mut inside = inner
                .trim_end_matches("</g>")
                .replace(" y=\"4\"", &format!(" y=\"{yy}\""));
            for d in self.details() {
                yy += 15.;
                let fit = fit_text(d, 10., width - 12.);
                write!(inside,r#"<text class="schematic-quantum-detail" {TEXT} x="0" y="{yy}" text-anchor="middle" font-size="10"{fit}>{}</text>"#,math(d)).unwrap()
            }
            inside.push_str("</g>");
            return (format!("quantum-shell-{width}-{height}"), shell, inside);
        }
        if self.family == Family::Uml && self.has("width") {
            return (String::new(), self.uml(), String::new());
        }
        if self.kind == "source" && !inner.is_empty() {
            let Point { x, y } = Point { x: 11., y: 0. }.rotate(self.turn);
            return (
                key.into(),
                vector.into(),
                format!(
                    r#"<path @3 d="M {} {} H {} M {} {} V {} M {} {} H {}" />"#,
                    x - 7.,
                    y + 0.,
                    x + 7.,
                    x + 0.,
                    y - 7.,
                    y + 7.,
                    -x - 7.,
                    -y + 0.,
                    -x + 7.
                ),
            );
        }
        (key.into(), vector.into(), inner.into())
    }
    /// Classifiers, states and frames, which grow with their text.
    fn uml(&self) -> String {
        let Point { x, y } = self.half;
        let u = milli;
        let (l, t, w, h) = (u(-x), u(-y), u(x * 2.), u(y * 2.));
        let shape = |extra: &str, h: f64, rx: &str| {
            format!(r#"<rect @3{extra} x="{l}" y="{t}" width="{w}" height="{h}"{rx} />"#)
        };
        let line = |d: String| format!(r#"<path @3 d="{d}" />"#);
        let label = |y: f64, size: u8, weight: &str| {
            format!(
                r#"<text class="schematic-uml-text" {TEXT} x="0" y="{}" text-anchor="middle" font-size="{size}"{weight}>VAL</text>"#,
                u(y)
            )
        };
        const BOLD: &str = r#" font-weight="600""#;
        let list = |key| {
            let rows = self.option(key).unwrap_or("").split(';').map(str::trim);
            rows.filter(|r| !r.is_empty()).collect::<Vec<_>>()
        };
        let rows = |out: &mut String, list: &[&str], y: f64| {
            for (i, row) in list.iter().enumerate() {
                write!(out, r#"<text class="schematic-uml-text schematic-uml-row" {TEXT} x="{}" y="{}" font-size="12">{}</text>"#, u(8. - x), u(y + 16. * i as f64), math(row)).unwrap()
            }
        };
        let r = u(x);
        if self.has("attributes") {
            let (attributes, operations) = (list("attributes"), list("operations"));
            let stereotype = self.stereotype();
            let a = 36. - y + if stereotype.is_some() { 14. } else { 0. };
            let b = a + 24f64.max(attributes.len() as f64 * 16. + 8.);
            let mut out = shape("", h, r#" rx="2""#);
            out += &line(format!("M {l} {} H {r} M {l} {} H {r}", u(a), u(b)));
            if let Some(s) = stereotype {
                write!(out, r#"<text class="schematic-uml-text schematic-uml-stereotype" {TEXT} x="0" y="{}" text-anchor="middle" font-size="11">«{}»</text>"#, u(13. - y), math(s)).unwrap()
            }
            let name = if stereotype.is_some() { 32. } else { 23. };
            out += &label(name - y, 13, BOLD);
            rows(&mut out, &attributes, a + 17.);
            rows(&mut out, &operations, b + 17.);
            return out;
        }
        if self.kind == "state" {
            let details = list("details");
            let mut out = shape("", h, r#" rx="10""#);
            if !details.is_empty() {
                out += &line(format!("M {l} {} H {r}", u(32. - y)))
            }
            out += &label(21. - y, 13, BOLD);
            rows(&mut out, &details, 49. - y);
            return out;
        }
        let b = u(y);
        let icon = match self.kind {
            "usecase" => {
                return format!(
                    r#"<ellipse @3 cx="0" cy="0" rx="{r}" ry="{b}" />{}"#,
                    label(4., 13, "")
                );
            }
            "lifeline" => {
                return format!(
                    r#"{}{}<path @3 stroke-dasharray="6 5" d="M 0 {} V {b}" />"#,
                    shape("", 32., r#" rx="2""#),
                    label(21. - y, 12, ""),
                    u(32. - y)
                );
            }
            "note" => {
                let (fold, drop) = (u(x - 14.), u(14. - y));
                return line(format!(
                    "M {l} {t} H {fold} L {r} {drop} V {b} H {l} Z M {fold} {t} V {drop} H {r}"
                )) + &label(4., 12, "");
            }
            "package" => {
                let tab = u(12. - y);
                let (from, to) = (u(54f64.min(x) - x), u(64f64.min(x + 10.) - x));
                return line(format!(
                    "M {l} {tab} V {b} H {r} V {t} H {from} L {to} {tab} Z"
                )) + &label(4., 13, "");
            }
            "activation" => return shape("", h, ""),
            "fragment" | "interaction" => {
                let word = if self.kind == "fragment" {
                    "alt"
                } else {
                    "ref"
                };
                return format!(
                    r#"{}{}<text class="schematic-uml-text" {TEXT} x="{}" y="{}" font-size="11">{word}</text>{}"#,
                    shape("", h, ""),
                    line(format!(
                        "M {l} {} H {} L {} {} V {t}",
                        u(20. - y),
                        u(58. - x),
                        u(68. - x),
                        u(10. - y)
                    )),
                    u(6. - x),
                    u(14. - y),
                    label(4., 12, "")
                );
            }
            "component" => {
                let (a, b, c) = (u(x - 22.), u(10. - y), u(25. - y));
                line(format!(
                    "M {a} {b} h 14 v 10 h -14 z M {a} {c} h 14 v 10 h -14 z"
                ))
            }
            "artifact" => line(format!("M {} {t} v 16 h 16", u(x - 16.))),
            "node" | "device" | "execution" => line(format!(
                "M {l} {} l 12 -10 h {w} l -12 10 M {r} {t} v {} l -12 10",
                u(10. - y),
                u(y * 2. - 10.)
            )),
            "partition" => line(format!("M {} {t} V {b}", u(28. - x))),
            _ => String::new(),
        };
        let region = if self.kind == "region" {
            r#" stroke-dasharray="6 4""#
        } else {
            ""
        };
        let round = if self.kind == "action" {
            r#" rx="10""#
        } else {
            r#" rx="1""#
        };
        shape(region, h, round) + &icon + &label(4., 12, "")
    }
}
impl Document<'_> {
    fn prefix(&self, r: RenderOptions<'_>) -> String {
        if r.id_prefix.bytes().any(|b| b.is_ascii_alphanumeric()) {
            return r
                .id_prefix
                .encode_utf16()
                .map(|n| {
                    if n < 128 && ((n as u8).is_ascii_alphanumeric() || n == 95 || n == 45) {
                        n as u8 as char
                    } else {
                        '-'
                    }
                })
                .collect();
        }
        let Sheet {
            x,
            y,
            width,
            height,
        } = self.sheet;
        let origin = if self.options.bounds.is_some() {
            "null".into()
        } else {
            format!("[{x},{y}]")
        };
        let l = match self.options.labels {
            Labels::Both => "both",
            Labels::None => "none",
            Labels::Id => "id",
            Labels::Value => "value",
        };
        let body = format!(
            r#"[{origin},{width},{height},{},"{l}",{},{}]"#,
            quote(self.title()),
            r.description.map_or("null".into(), quote),
            self.document_json()
        );
        format!("schematic-{}", hash(&body))
    }
    fn reference(
        &self,
        out: &mut String,
        i: usize,
        a: &Annotation<'_>,
        p: &str,
        r: RenderOptions<'_>,
    ) {
        out.push_str("<g class=\"schematic-annotation\"");
        if r.mode == Mode::Full {
            let (from, to) = (xml(&self.endpoint(a.from)), xml(&self.endpoint(a.to)));
            let quantity = a.quantity.as_str();
            let (key, value, _) = a.quantity.setting();
            write!(out, r#" data-annotation-index="{i}" data-annotation-quantity="{quantity}" data-annotation-from="{from}" data-annotation-to="{to}" data-annotation-label="{}" data-annotation-side="{}" data-annotation-{key}="{value}" data-source-line="{}" role="group" aria-label="{quantity}"#, xml(a.label), a.side, a.line).unwrap();
            if !a.label.is_empty() {
                write!(out, " {}", xml(&math_label_text(a.label))).unwrap()
            }
            match a.quantity {
                Quantity::Voltage(_) => write!(out, " positive at {from}, negative at {to}\""),
                Quantity::Current(_) => write!(out, " from {from} to {to}\""),
            }
            .unwrap()
        }
        let class = format!("schematic-annotation--{}", a.quantity.as_str());
        write!(out, "><path {} d=\"", r.paint(a.color, &class)).unwrap();
        a.path(out).unwrap();
        if !a.quantity.signs() {
            write!(out, "\" marker-end=\"url(#{p}-marker-arrow)").unwrap()
        }
        out.push_str("\" />");
        if !a.label.is_empty() {
            let Point { x, y } = a.mark.label;
            write!(out, r#"<text class="schematic-connection-label schematic-annotation-label" {TEXT} x="{x}" y="{y}" text-anchor="{}" font-size="11">"#, a.mark.anchor).unwrap();
            spans(out, a.label).unwrap();
            out.push_str("</text>")
        }
        out.push_str("</g>")
    }
    /// Render an accessible figure or standalone SVG with optional semantic hooks.
    pub fn render(&self, r: RenderOptions<'_>) -> Result<String> {
        let max = self.options.limits.svg_output_bytes;
        let fail = || err(Limit, 0, "SVG output limit").with_subcode(Subcode::SvgByteLimit);
        if r.id_prefix.len() > max || r.description.is_some_and(|s| s.len() > max) {
            return Err(fail());
        }
        let p = self.prefix(r);
        let full = r.mode == Mode::Full;
        let styles = r.mode != Mode::Static;
        let (nodes, ports) = (full && r.nodes, full && r.ports);
        let mut defs = String::new();
        if styles {
            let s = generated::STYLE;
            defs = format!("{}{}{}", s[0], if ports { s[1] } else { "" }, s[2]).replace("PROBE", &p)
        }
        let mut symbols = HashSet::new();
        for (i, &m) in MARKERS[1..].iter().enumerate() {
            if self.wires.iter().any(|w| {
                let (a, b) = w.markers();
                a == m || b == m
            }) || m == "arrow" && self.annotations.iter().any(|a| !a.quantity.signs())
            {
                defs.push_str(&generated::MARKUP[i].replace("PROBE", &p))
            }
        }
        let mut body = self.traces(&p, r)?;
        for (i, c) in self.components.iter().enumerate() {
            let (key, vec, inner) = c.template();
            if !key.is_empty() && symbols.insert(key.clone()) {
                write!(
                    defs,
                    r#"<g id="{p}-symbol-{key}">{}</g>"#,
                    r.expand(&vec, c)
                )
                .unwrap()
            }
            let id = c.id;
            let k = c.kind;
            body.push_str("<g class=\"schematic-component\"");
            if nodes {
                write!(body,r#" data-node-id="{id}" data-node-kind="{k}" data-node-label="{}" data-component="{id}" data-kind="{k}" data-source-line="{}""#,xml(c.label),c.line).unwrap();
                for key in ["orientation", "fit"] {
                    if let Some(v) = get(&c.attrs, key) {
                        write!(body, " data-{key}=\"{v}\"").unwrap()
                    }
                }
            }
            write!(
                body,
                " transform=\"translate({} {})\"",
                c.center.x, c.center.y
            )
            .unwrap();
            if full {
                if !ports {
                    body.push_str(" tabindex=\"0\"")
                }
                write!(body, " role=\"group\" aria-label=\"{id}, {k}").unwrap();
                for s in [math_label_text(c.label).as_ref(), &c.metadata()] {
                    if !s.is_empty() {
                        write!(body, ", {}", xml(s)).unwrap()
                    }
                }
                body.push('"')
            }
            body.push('>');
            let vid = format!("{p}-node-{i}-vector");
            let attr = if styles {
                format!(" id=\"{vid}\"")
            } else {
                String::new()
            };
            let turn = if c.turn == 0 {
                String::new()
            } else {
                format!(" transform=\"rotate({})\"", c.turn as u16 * 90)
            };
            if key.is_empty() {
                write!(
                    body,
                    r#"<g{attr} class="schematic-component-vector"{turn}>{}</g>"#,
                    r.expand(&vec, c)
                )
                .unwrap()
            } else {
                write!(
                    body,
                    r##"<use{attr} {} href="#{p}-symbol-{key}"{turn} />"##,
                    r.paint(c.color, "schematic-component-vector")
                )
                .unwrap()
            }
            if styles {
                body.push_str(&glow(&vid, &p))
            }
            body.push_str(&r.expand(&inner, c));
            let labels = c.text();
            if labels.iter().any(|l| !l.text.is_empty()) {
                if !styles {
                    write!(body, r#"<g {TEXT} text-anchor="middle" font-size="12">"#).unwrap()
                }
                for (which, l) in labels.iter().enumerate() {
                    if l.text.is_empty() {
                        continue;
                    }
                    let cls = if which == 0 { "designator" } else { "label" };
                    write!(
                        body,
                        r#"<text class="schematic-{cls}" x="{}" y="{}""#,
                        milli(l.x),
                        milli(l.y)
                    )
                    .unwrap();
                    if l.anchor != "middle" {
                        write!(body, " text-anchor=\"{}\"", l.anchor).unwrap()
                    }
                    body.push('>');
                    if which == 0 {
                        body.push_str(l.text)
                    } else {
                        spans(&mut body, l.text).unwrap()
                    }
                    body.push_str("</text>")
                }
                if !styles {
                    body.push_str("</g>")
                }
            }
            if ports {
                let paint = r.paint(c.color, "schematic-port-hotspot");
                for port in c.ports() {
                    let name = xml(port.name);
                    write!(body,r#"<circle {paint} cx="{}" cy="{}" r="4" fill="transparent" stroke="transparent" stroke-width="8" vector-effect="non-scaling-stroke" pointer-events="all" data-port-id="{name}" data-parent-node="{id}" tabindex="0" role="button" aria-label="{id} port {name}" />"#,milli(port.point.x-c.center.x),milli(port.point.y-c.center.y)).unwrap();
                    if body.len() > max {
                        return Err(fail());
                    }
                }
            }
            body.push_str("</g>");
            if body.len() + defs.len() > max {
                return Err(fail());
            }
        }
        for (i, a) in self.annotations.iter().enumerate() {
            self.reference(&mut body, i, a, &p, r);
            if body.len() + defs.len() > max {
                return Err(fail());
            }
        }
        let Sheet {
            x,
            y,
            width: w,
            height: h,
        } = self.sheet;
        let (nc, nw) = (self.components.len(), self.wires.len());
        let title = xml(self.title());
        let desc = r.description.map(xml).unwrap_or_else(|| {
            format!(
                "{nc} component{} and {nw} connection{}.",
                plural(nc),
                plural(nw)
            )
        });
        let role = if full { "group" } else { "img" };
        let ink = r
            .palette
            .and_then(|p| p.get("ink"))
            .map_or(String::new(), |s| format!(" color=\"{}\"", xml(s)));
        let mut out = String::new();
        if !r.standalone {
            write!(
                out,
                r#"<figure class="schematic-frame"{}>"#,
                if full { " data-schematic" } else { "" }
            )
            .unwrap()
        }
        write!(out,r#"<svg class="schematic-svg" xmlns="http://www.w3.org/2000/svg" viewBox="{x} {y} {w} {h}" width="{w}" height="{h}" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" font-family="Arial, Helvetica, 'Liberation Sans', Arimo, sans-serif"{ink} role="{role}" aria-labelledby="{p}-title {p}-description" preserveAspectRatio="xMidYMid meet"><title id="{p}-title">{title}</title><desc id="{p}-description">{desc}</desc>"#).unwrap();
        if !defs.is_empty() {
            write!(out, "<defs>{defs}</defs>").unwrap()
        }
        let origin = if x == 0. && y == 0. {
            String::new()
        } else {
            format!(" x=\"{x}\" y=\"{y}\"")
        };
        if let Some(bg) = r.palette.and_then(|p| p.get("surface")) {
            write!(
                out,
                r#"<rect{origin} width="100%" height="100%" fill="{}" />"#,
                xml(bg)
            )
            .unwrap()
        } else if styles {
            write!(
                out,
                r#"<rect class="schematic-surface"{origin} width="100%" height="100%" />"#
            )
            .unwrap()
        }
        if styles {
            write!(out,r#"<rect class="schematic-grid"{origin} width="100%" height="100%" fill="url(#{p}-grid)" />"#).unwrap()
        }
        write!(out, "<g class=\"schematic-vectors\">{body}</g></svg>").unwrap();
        if !r.standalone {
            write!(out, "<figcaption>{title}</figcaption></figure>").unwrap()
        }
        if out.len() > max {
            Err(fail())
        } else {
            Ok(out)
        }
    }
}
