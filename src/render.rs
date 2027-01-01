use super::*;
#[path = "traces.rs"]
mod traces;
use document::Q;
use generated::{MARKERS, PAINT};
use math::Num as N;
use shape::Pen;
use std::fmt::Write;
use svg::Esc;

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
/// Options for `@schemd/core`-compatible SVG rendering.
#[derive(Debug, Clone, Copy)]
pub struct RenderOptions<'a> {
    /// Rendering mode.
    pub mode: Mode,
    /// Emit bare `<svg>` without `<figure>` wrapper.
    pub standalone: bool,
    /// Prefix for generated SVG IDs.
    pub id_prefix: &'a str,
    /// Optional `<desc>` override.
    pub description: Option<&'a str>,
    /// Emit `data-node-*` hooks in [`Mode::Full`].
    pub nodes: bool,
    /// Emit `data-port-*` hooks in [`Mode::Full`].
    pub ports: bool,
    /// Emit `data-wire-*` hooks in [`Mode::Full`].
    pub wires: bool,
    /// Optional concrete palette override.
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
struct Paint<'a>(RenderOptions<'a>, &'a str, &'a str, Option<&'a str>);
impl fmt::Display for Paint<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.write_paint_fmt(f, self.1, self.2, self.3)
    }
}
fn write_fit_text(out: &mut String, s: &str, size: f64, w: f64) {
    if text_width(s, size, false) > w {
        w!(
            out,
            r#" textLength="{}" lengthAdjust="spacingAndGlyphs""#,
            N(w.floor().max(1.))
        );
    }
}
fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}
struct FnvUtf16(u32);
impl Write for FnvUtf16 {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut h = self.0;
        if s.is_ascii() {
            for &b in s.as_bytes() {
                h = (h ^ u32::from(b)).wrapping_mul(16777619);
            }
        } else {
            for ch in s.encode_utf16() {
                h = (h ^ u32::from(ch)).wrapping_mul(16777619);
            }
        }
        self.0 = h;
        Ok(())
    }
}
impl FnvUtf16 {
    fn finish(mut self) -> String {
        let (mut d, mut p) = ([0u8; 8], 8);
        loop {
            p -= 1;
            let r = (self.0 % 36) as u8;
            d[p] = if r < 10 { b'0' + r } else { b'a' + r - 10 };
            self.0 /= 36;
            if self.0 == 0 {
                return format!("schematic-{}", std::str::from_utf8(&d[p..]).unwrap());
            }
        }
    }
}
fn math(s: &str) -> String {
    render_math_label(s)
        .replace('@', "\u{1}")
        .replace("VAL", "\u{2}")
}
const GATE: Pen = Pen {
    line: " @3",
    solid: "",
    end: " />",
};
const BLOCK: Pen = Pen {
    line: " @0",
    solid: " @1",
    ..GATE
};
const TEXT: &str = r#"fill="currentColor" stroke="none""#;
const VEC: &str = "var(--schematic-vector,var(--schematic-vector-fallback,currentColor))";
const STATES: &[&str] = &[
    ":hover",
    ":focus",
    ".is-hovered",
    ".is-active",
    ".is-selected",
];

fn write_sel(out: &mut String, tail: &str) {
    for (i, &s) in STATES.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        w!(out, ".schematic-component{s}{tail}");
        if i == 1 {
            w!(out, ",.schematic-component:focus-within{tail}");
        }
    }
    for s in STATES {
        w!(out, ",.schematic-wire{s}{tail}");
    }
}

#[inline(never)]
fn write_style_defs(out: &mut String, p: &str, ports: bool) {
    w!(
        out,
        "<style>.schematic-token{{fill:none;stroke:{VEC};stroke-linecap:round;stroke-linejoin:round;stroke-width:var(--schematic-stroke-width,1.65);vector-effect:non-scaling-stroke}}.schematic-marker-carrier{{stroke-width:0!important}}.schematic-node-fill{{fill:{VEC}}}.schematic-designator,.schematic-label,.schematic-gate-symbol,.schematic-quantum-detail,.schematic-pin-label,.schematic-uml-text,.schematic-connection-label{{fill:currentColor}}.schematic-designator,.schematic-label{{stroke:none;font-size:12px}}.schematic-designator:not([text-anchor]),.schematic-label:not([text-anchor]){{text-anchor:middle}}.schematic-uml-row{{font-size:12px}}.schematic-uml-stereotype{{font-size:11px}}.schematic-connection-label{{font-size:11px;paint-order:stroke;stroke:var(--schematic-surface,#fff);stroke-width:4;stroke-linejoin:round}}.schematic-surface{{fill:var(--schematic-surface,transparent)}}.schematic-grid-line{{fill:none;stroke:var(--schematic-grid,currentColor);stroke-width:1;opacity:.12;vector-effect:non-scaling-stroke}}"
    );
    if ports {
        w!(
            out,
            ".schematic-port-hotspot{{fill:transparent!important;stroke:transparent!important;stroke-width:8;vector-effect:non-scaling-stroke;pointer-events:all;outline:none}}.schematic-port-hotspot:focus-visible{{fill:{VEC}!important;fill-opacity:.22!important;stroke:{VEC}!important;stroke-width:2}}"
        );
    }
    out.push_str(".schematic-component,.schematic-wire{outline:none;transition:opacity .2s ease,filter .2s ease}.schematic-component .schematic-token,.schematic-wire .schematic-token{transition:stroke .2s ease,fill .2s ease,color .2s ease,opacity .2s ease,stroke-width .2s ease}.schematic-glow-layer{opacity:0;pointer-events:none;transition:opacity .2s ease}");
    write_sel(out, ">.schematic-glow-layer");
    out.push_str("{opacity:1}.schematic-component.is-degraded,.schematic-wire.is-degraded{opacity:.45}.schematic-component.is-degraded>.schematic-glow-layer,.schematic-wire.is-degraded>.schematic-glow-layer{opacity:0}");
    write_sel(out, " .schematic-token");
    w!(
        out,
        "{{stroke-width:var(--schematic-interactive-stroke-width,2.25)}}.schematic-port-hotspot{{fill:{VEC}!important;fill-opacity:0;transition:fill-opacity .2s ease,opacity .2s ease}}"
    );
    for (i, s) in STATES.iter().enumerate() {
        w!(
            out,
            "{}.schematic-port-hotspot{s}",
            if i == 0 { "" } else { "," }
        );
    }
    w!(
        out,
        "{{fill-opacity:.2}}.schematic-port-hotspot.is-degraded{{opacity:.45}}@media(prefers-reduced-motion:reduce){{.schematic-component,.schematic-wire,.schematic-token,.schematic-glow-layer,.schematic-port-hotspot{{transition:none}}}}</style><pattern id=\"{p}-grid\" width=\"20\" height=\"20\" patternUnits=\"userSpaceOnUse\"><path class=\"schematic-grid-line\" d=\"M20 0H0V20\" /></pattern><filter id=\"{p}-schematic-glow-filter\" x=\"-30%\" y=\"-30%\" width=\"160%\" height=\"160%\" color-interpolation-filters=\"sRGB\"><feGaussianBlur stdDeviation=\"2.2\" result=\"blur\" /><feMerge><feMergeNode in=\"blur\" /><feMergeNode in=\"SourceGraphic\" /></feMerge></filter>"
    );
}

#[inline(never)]
fn write_marker_def(out: &mut String, p: &str, idx: usize) {
    const DIAMOND: &str = "M0 6 6 1 12 6 6 11Z";
    const SPECS: &[([u8; 4], &str, u8)] = &[
        ([8, 8, 8, 4], "M0 0 8 4 0 8Z", 0),
        ([9, 10, 9, 5], "M0 0 9 5 0 10", 1),
        ([8, 8, 4, 4], "", 2),
        ([12, 12, 11, 6], "M0 1 11 6 0 11Z", 1),
        ([13, 12, 12, 6], DIAMOND, 1),
        ([13, 12, 12, 6], DIAMOND, 3),
    ];
    let ([w, h, rx, ry], d, kind) = SPECS[idx];
    let name = MARKERS[idx + 1];
    let orient = if kind == 2 {
        ""
    } else {
        r#" orient="auto-start-reverse" overflow="visible""#
    };
    w!(
        out,
        r#"<marker id="{p}-marker-{name}" viewBox="0 0 {w} {h}" refX="{rx}" refY="{ry}" markerWidth="{w}" markerHeight="{h}" markerUnits="userSpaceOnUse"{orient}>"#
    );
    match kind {
        0 => w!(out, r#"<path d="{d}" fill="context-stroke" />"#),
        1 => w!(
            out,
            r#"<path d="{d}" fill="none" stroke="context-stroke" stroke-width="1.5" />"#
        ),
        2 => out.push_str(r#"<circle cx="4" cy="4" r="3" fill="context-stroke" />"#),
        _ => w!(
            out,
            r#"<path d="{d}" fill="context-stroke" stroke="context-stroke" />"#
        ),
    }
    out.push_str("</marker>");
}

impl RenderOptions<'_> {
    #[inline(never)]
    fn write_paint_fmt(
        &self,
        out: &mut dyn Write,
        s: &str,
        extra: &str,
        sig: Option<&str>,
    ) -> fmt::Result {
        let (k, v) = format::color_cow(s);
        out.write_str("class=\"schematic-token schematic-token--")?;
        match k {
            "alias" => write!(out, "alias schematic-color--{v}")?,
            "css" => out.write_str("custom")?,
            _ => out.write_str(&v)?,
        }
        if !extra.is_empty() {
            write!(out, " {extra}")?;
        }
        if let Some(kind) = sig {
            write!(out, " schematic-signal--{kind}")?;
        }
        out.write_char('"')?;
        if extra.contains("schematic-node-fill") {
            out.write_str(" fill=\"currentColor\"")?;
        }
        if let Some(pal) = self.palette {
            let col = if k == "css" {
                Some(v.as_ref())
            } else {
                pal.get(&v).or_else(|| pal.get("ink"))
            };
            if let Some(col) = col {
                write!(out, " color=\"{}\"", Esc(col))?;
            }
        } else if k == "css" {
            write!(
                out,
                " style=\"color:{};--schematic-vector:{}\"",
                Esc(&v),
                Esc(&v)
            )?;
        } else if k != "token" {
            write!(
                out,
                " style=\"color:var(--schematic-color-{v},var(--schematic-vector-fallback,currentColor));--schematic-vector:var(--schematic-color-{v},var(--schematic-vector-fallback,currentColor))\""
            )?;
        }
        Ok(())
    }
    #[inline(never)]
    fn write_expanded(&self, out: &mut String, s: &str, c: &Component<'_>) {
        const GATE_CLS: &str =
            r#"class="schematic-token schematic-token--blue schematic-gate-symbol""#;
        let (b, qfit, mut lit, mut i) = (
            s.as_bytes(),
            c.family == Family::Quantum && s.contains(r#"font-size="14">VAL<"#),
            0,
            0,
        );
        while i < b.len() {
            match b[i] {
                b'c' if s[i..].starts_with(GATE_CLS) => {
                    out.push_str(&s[lit..i]);
                    w!(
                        out,
                        "{}",
                        Paint(*self, c.color, "schematic-gate-symbol", None)
                    );
                    i += GATE_CLS.len();
                    lit = i;
                }
                b'@' if matches!(b.get(i + 1), Some(b'0'..=b'3')) => {
                    out.push_str(&s[lit..i]);
                    match b[i + 1] {
                        b'0' | b'1' => {
                            let p = PAINT[(b[i + 1] - b'0') as usize];
                            out.push_str(if self.palette.is_some() {
                                p.split(" style=").next().unwrap()
                            } else {
                                p
                            });
                        }
                        b'2' => w!(
                            out,
                            "{}",
                            Paint(*self, c.color, "schematic-node-fill", None)
                        ),
                        _ => w!(out, "{}", Paint(*self, c.color, "", None)),
                    }
                    i += 2;
                    lit = i;
                }
                b'>' if s[i..].starts_with(">VAL<") => {
                    out.push_str(&s[lit..i]);
                    if qfit {
                        write_fit_text(out, c.label, 14., c.gate_width() - 12.);
                    }
                    out.push('>');
                    let _ = math::spans(out, c.label);
                    out.push('<');
                    i += 5;
                    lit = i;
                }
                1 | 2 => {
                    out.push_str(&s[lit..i]);
                    out.push_str(if b[i] == 1 { "@" } else { "VAL" });
                    i += 1;
                    lit = i;
                }
                _ => i += 1,
            }
        }
        out.push_str(&s[lit..]);
    }
}
impl Component<'_> {
    fn write_metadata(&self, out: &mut String) {
        let opt = |k| self.option(k).unwrap_or("");
        let push = |out: &mut String, s: &str| {
            if !s.is_empty() {
                w!(out, ", {}", Esc(s));
            }
        };
        match self.kind {
            "ic" => return w!(out, ", {} pins", self.pins.len()),
            "transformer" => {
                push(out, opt("core"));
                let d = opt("dots");
                if d != "none" {
                    w!(out, ", {} dots", Esc(d));
                }
            }
            "ground" => push(out, opt("style")),
            _ if self.family == Family::Uml => (),
            _ if self.family == Family::Quantum => {
                for key in ["operator", "control"] {
                    push(out, opt(key));
                }
                for key in ["controls", "targets"] {
                    let n = self.count(key);
                    if n > 0 {
                        w!(out, ", {n} {key}");
                    }
                }
                for d in self.details() {
                    push(out, d);
                }
            }
            _ => push(out, opt("type")),
        }
        if matches!(self.family, Family::Digital | Family::Quantum) && self.count("width") > 1 {
            w!(out, ", {} bit", self.count("width"));
        }
    }
    fn is_static_template(&self) -> bool {
        self.kind != "ic"
            && self.kind != "source"
            && !(self.family == Family::Digital && self.has("standard"))
            && !self.has("fit")
            && !(self.family == Family::Quantum && self.details().next().is_some())
            && !(self.family == Family::Uml && self.has("width"))
    }
    #[inline(never)]
    fn template(&self) -> (String, String, String) {
        let (key, vector, inner) = generated::template(self.variant);
        let (x, y) = (self.half.x, self.half.y);
        if self.kind == "ic" {
            let (w, h) = (x - 16., y - 16.);
            let mut out = format!(
                r#"<rect @3 x="{}" y="{}" width="{}" height="{}" rx="3" />"#,
                N(-w),
                N(-h),
                N(w * 2.),
                N(h * 2.)
            );
            for &Pin(name, px, py, n, m) in self.pins.iter() {
                let (a, b) = (px as f64 / 1000., py as f64 / 1000.);
                let (tx, ty, anchor, rot) = match n {
                    -1 => {
                        w!(
                            &mut out,
                            r#"<path @3 d="M {} {} H {}" />"#,
                            N(a),
                            N(b),
                            N(-w)
                        );
                        (5. - w, b + 3., "start", None)
                    }
                    1 => {
                        w!(
                            &mut out,
                            r#"<path @3 d="M {} {} H {}" />"#,
                            N(w),
                            N(b),
                            N(a)
                        );
                        (w - 5., b + 3., "end", None)
                    }
                    _ => {
                        let z = f64::from(m) * (h - 5.);
                        let (y0, y1) = if m < 0 { (b, -h) } else { (h, b) };
                        w!(
                            &mut out,
                            r#"<path @3 d="M {} {} V {}" />"#,
                            N(a),
                            N(y0),
                            N(y1)
                        );
                        (a, z, "start", Some((if m < 0 { 90 } else { -90 }, a, z)))
                    }
                };
                w!(
                    &mut out,
                    r#"<text class="schematic-pin-label" {TEXT} x="{}" y="{}" text-anchor="{anchor}" font-size="10""#,
                    N(tx),
                    N(ty)
                );
                write_fit_text(&mut out, name, 10., if n == 0 { h - 10. } else { w - 10. });
                if let Some((deg, rx, ry)) = rot {
                    w!(
                        &mut out,
                        r#" transform="rotate({deg} {} {})""#,
                        N(rx),
                        N(ry)
                    );
                }
                w!(
                    &mut out,
                    ">{}</text>",
                    if name == "VAL" { "\u{2}" } else { name }
                );
            }
            let mut inn = format!(
                r#"<text class="schematic-gate-symbol" {TEXT} x="0" y="4" text-anchor="middle" font-size="12""#
            );
            write_fit_text(&mut inn, self.label, 12., 2. * w - 12.);
            inn.push_str(">VAL</text>");
            return (String::new(), out, inn);
        }
        let gate = self.family == Family::Digital && self.option("standard").is_some();
        if let Some((key, vector)) = self.shape(if gate { &GATE } else { &BLOCK }) {
            let inner = if gate && self.option("standard") == Some("iec") {
                let sign = match self.kind {
                    "and" | "nand" => "&amp;",
                    "or" | "nor" => "≥1",
                    "not" => "1",
                    _ => "=1",
                };
                format!(
                    r#"<text class="schematic-token schematic-token--blue schematic-gate-symbol" {TEXT} x="0" y="4" text-anchor="middle" font-size="14">{sign}</text>"#
                )
            } else if matches!(self.kind, "controlled" | "cphase") {
                let op = if self.kind == "cphase" {
                    "P"
                } else {
                    self.option("operator").unwrap_or("")
                };
                let mut text = String::new();
                if !op.is_empty() {
                    let value = math(op);
                    let vertical = self.turn % 2 == 1 && op.encode_utf16().nth(1).is_some();
                    text.push_str(if vertical {
                        r#"<g @3 transform="rotate(90)">"#
                    } else {
                        "<g @3>"
                    });
                    for target in self.pins.iter().filter(|p| p.0.starts_with("target")) {
                        let Point { x, y } = Point {
                            x: 0.,
                            y: target.2 as f64 / 1000.,
                        }
                        .rotate(self.turn - u8::from(vertical));
                        write!(&mut text,r#"<text class="schematic-gate-symbol" {TEXT} x="{}" y="{}" text-anchor="middle" font-size="10""#,N(x),N(y+3.5)).unwrap();
                        write_fit_text(&mut text, op, 10., 44.);
                        write!(&mut text, ">{value}</text>").unwrap();
                    }
                    text.push_str("</g>");
                }
                text
            } else {
                inner
            };
            return (key, vector, inner);
        }
        if key.starts_with("quantum-shell") && self.details().next().is_some() {
            let width = self.gate_width();
            let (w, x, height) = (milli(width / 2.), milli(width / 2. + 23.), y * 2.);
            let shell = format!(
                r#"<rect @0 x="-{}" y="-{}" width="{}" height="{}" rx="3" /><path @0 d="M -{} 0 H -{} M {} 0 H {}" />"#,
                N(w),
                N(y),
                N(width),
                N(height),
                N(x),
                N(w),
                N(w),
                N(x)
            );
            let mut yy = 4. - 7.5 * self.details().count() as f64;
            let mut inside = inner
                .trim_end_matches("</g>")
                .replace(" y=\"4\"", &format!(" y=\"{}\"", N(yy)));
            for d in self.details() {
                yy += 15.;
                w!(
                    &mut inside,
                    r#"<text class="schematic-quantum-detail" {TEXT} x="0" y="{}" text-anchor="middle" font-size="10""#,
                    N(yy)
                );
                write_fit_text(&mut inside, d, 10., width - 12.);
                w!(&mut inside, ">{}</text>", math(d));
            }
            inside.push_str("</g>");
            return (format!("quantum-shell-{width}-{height}"), shell, inside);
        }
        if self.family == Family::Uml && self.has("width") {
            return (String::new(), self.uml(None), String::new());
        }
        if self.kind == "source" && !inner.is_empty() {
            let Point { x, y } = Point { x: 11., y: 0. }.rotate(self.turn);
            return (
                key,
                vector,
                format!(
                    r#"<path @3 d="M {} {} H {} M {} {} V {} M {} {} H {}" />"#,
                    N(x - 7.),
                    N(y),
                    N(x + 7.),
                    N(x),
                    N(y - 7.),
                    N(y + 7.),
                    N(-x - 7.),
                    N(-y),
                    N(-x + 7.)
                ),
            );
        }
        (key, vector, inner)
    }
    #[inline(never)]
    pub(crate) fn uml(&self, color: Option<&str>) -> String {
        let paint = if color.is_some() { "" } else { " @3" };
        let text = color.map(|c| format!(r#"fill="{}" stroke="none""#, Esc(c)));
        let ink = text.as_deref().unwrap_or(TEXT);
        let content = |s: &str, size: u8| {
            if color.is_none() {
                return math(s);
            }
            let mut buf = String::new();
            spans_resvg(&mut buf, s, f64::from(size)).unwrap();
            buf
        };
        let Point { x, y } = self.half;
        let (l, t, w, r, b) = (N(-x), N(-y), N(x * 2.), N(x), N(y));
        let shape = |extra: &str, h: f64, rx: &str| {
            format!(
                r#"<rect{paint}{extra} x="{l}" y="{t}" width="{w}" height="{}"{rx} />"#,
                N(h)
            )
        };
        let line = |d: String| format!(r#"<path{paint} d="{d}" />"#);
        let label = |y: f64, size: u8, weight: &str| {
            let x = if matches!(self.kind, "node" | "device" | "execution") {
                -6
            } else {
                0
            };
            let name = if color.is_some() {
                content(
                    if self.label.is_empty() {
                        self.id
                    } else {
                        self.label
                    },
                    size,
                )
            } else {
                "VAL".into()
            };
            format!(
                r#"<text class="schematic-uml-text" {ink} x="{x}" y="{}" text-anchor="middle" font-size="{size}"{weight}>{name}</text>"#,
                N(y)
            )
        };
        const BOLD: &str = r#" font-weight="600""#;
        let list = |key| {
            self.option(key)
                .unwrap_or("")
                .split(';')
                .map(str::trim)
                .filter(|r| !r.is_empty())
                .collect::<Vec<_>>()
        };
        let rows = |out: &mut String, list: &[&str], y: f64| {
            for (i, row) in list.iter().enumerate() {
                w!(
                    out,
                    r#"<text class="schematic-uml-text schematic-uml-row" {ink} x="{}" y="{}" font-size="12">{}</text>"#,
                    N(8. - x),
                    N(y + 16. * i as f64),
                    content(row, 12)
                );
            }
        };
        if self.has("attributes") {
            let (attributes, operations, st) =
                (list("attributes"), list("operations"), self.stereotype());
            let a = 36. - y + if st.is_some() { 14. } else { 0. };
            let bb = a + 24f64.max(attributes.len() as f64 * 16. + 8.);
            let mut out = shape("", y * 2., r#" rx="2""#)
                + &line(format!("M {l} {} H {r} M {l} {} H {r}", N(a), N(bb)));
            if let Some(s) = st {
                w!(
                    &mut out,
                    r#"<text class="schematic-uml-text schematic-uml-stereotype" {ink} x="0" y="{}" text-anchor="middle" font-size="11">«{}»</text>"#,
                    N(13. - y),
                    content(s, 11)
                );
            }
            out += &label(if st.is_some() { 32. } else { 23. } - y, 13, BOLD);
            rows(&mut out, &attributes, a + 17.);
            rows(&mut out, &operations, bb + 17.);
            return out;
        }
        if self.kind == "state" {
            let details = list("details");
            let mut out = shape("", y * 2., r#" rx="10""#);
            if !details.is_empty() {
                out += &line(format!("M {l} {} H {r}", N(32. - y)));
            }
            out += &label(21. - y, 13, BOLD);
            rows(&mut out, &details, 49. - y);
            return out;
        }
        let icon = match self.kind {
            "usecase" => {
                return format!(
                    r#"<ellipse{paint} cx="0" cy="0" rx="{r}" ry="{b}" />{}"#,
                    label(4., 13, "")
                );
            }
            "lifeline" => {
                return format!(
                    r#"{}{}<path{paint} stroke-dasharray="6 5" d="M 0 {} V {b}" />"#,
                    shape("", 32., r#" rx="2""#),
                    label(21. - y, 12, ""),
                    N(32. - y)
                );
            }
            "note" => {
                return line(format!(
                    "M {l} {t} H {} L {r} {} V {b} H {l} Z M {} {t} V {} H {r}",
                    N(x - 14.),
                    N(14. - y),
                    N(x - 14.),
                    N(14. - y)
                )) + &label(4., 12, "");
            }
            "package" => {
                return line(format!("M{l} {t}H0v12H{r}V{b}H{l}ZM{l} {}H0", N(12. - y)))
                    + &label(10., 13, "");
            }
            "node" | "device" | "execution" => {
                let (a, h) = (N(x - 12.), N(10. - y));
                return line(format!(
                    "M{l} {h}l12-10H{r}V{}l-12 10H{l}Z M{l} {h}H{a}V{b}M{a} {h}l12-10",
                    N(y - 10.)
                )) + &label(9., 12, "");
            }
            "activation" => return shape("", y * 2., ""),
            "fragment" | "interaction" => {
                return format!(
                    r#"{}{}<text class="schematic-uml-text" {ink} x="{}" y="{}" font-size="11">{}</text>{}"#,
                    shape("", y * 2., ""),
                    line(format!(
                        "M {l} {} H {} L {} {} V {t}",
                        N(20. - y),
                        N(58. - x),
                        N(68. - x),
                        N(10. - y)
                    )),
                    N(6. - x),
                    N(14. - y),
                    if self.kind == "fragment" {
                        "alt"
                    } else {
                        "ref"
                    },
                    label(4., 12, "")
                );
            }
            "component" | "artifact" => {
                let icon = if self.kind == "component" {
                    "h14v16h-14zm-3 3h6v4h-6zm0 6h6v4h-6z"
                } else {
                    "h9l5 5v11h-14zm9 0v5h5"
                };
                return shape("", y * 2., r#" rx="1""#)
                    + &line(format!("M{} {}{icon}", N(x - 20.), N(4. - y)))
                    + &label(9., 12, "");
            }
            "partition" => line(format!("M{} {t}V{b}", N(10. - x))),
            _ => String::new(),
        };
        shape(
            if self.kind == "region" {
                r#" stroke-dasharray="6 4""#
            } else {
                ""
            },
            y * 2.,
            if self.kind == "action" {
                r#" rx="10""#
            } else {
                r#" rx="1""#
            },
        ) + &icon
            + &label(4., 12, "")
    }
}
impl Document<'_> {
    fn prefix(&self, r: RenderOptions<'_>) -> String {
        if r.id_prefix.bytes().any(|b| b.is_ascii_alphanumeric()) {
            return r
                .id_prefix
                .encode_utf16()
                .map(|n| {
                    if n < 128 && ((n as u8).is_ascii_alphanumeric() || matches!(n, 95 | 45)) {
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
        let l = match self.options.labels {
            Labels::Both => "both",
            Labels::None => "none",
            Labels::Id => "id",
            Labels::Value => "value",
        };
        let mut h = FnvUtf16(2166136261u32);
        if self.options.bounds.is_some() {
            w!(
                &mut h,
                "[null,{},{},{},\"{l}\",",
                N(width),
                N(height),
                Q(self.title())
            );
        } else {
            w!(
                &mut h,
                "[[{},{}],{},{},{},\"{l}\",",
                N(x),
                N(y),
                N(width),
                N(height),
                Q(self.title())
            );
        }
        match r.description {
            Some(d) => w!(&mut h, "{},", Q(d)),
            None => {
                let _ = h.write_str("null,");
            }
        }
        let _ = self.write_json(&mut h);
        let _ = h.write_char(']');
        h.finish()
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
            let (fc, tc, q) = (
                self.components[a.from.component].id,
                self.components[a.to.component].id,
                a.quantity.as_str(),
            );
            let (key, val, _) = a.quantity.setting();
            w!(
                out,
                r#" data-annotation-index="{i}" data-annotation-quantity="{q}" data-annotation-from="{fc}.{}" data-annotation-to="{tc}.{}" data-annotation-label="{}" data-annotation-side="{}" data-annotation-{key}="{val}" data-source-line="{}" role="group" aria-label="{q}"#,
                a.from.port,
                a.to.port,
                Esc(a.label),
                a.side,
                a.line
            );
            if !a.label.is_empty() {
                w!(out, " {}", Esc(&math_label_text(a.label)));
            }
            match a.quantity {
                Quantity::Voltage(_) => w!(
                    out,
                    " positive at {fc}.{}, negative at {tc}.{}\"",
                    a.from.port,
                    a.to.port
                ),
                Quantity::Current(_) => {
                    w!(out, " from {fc}.{} to {tc}.{}\"", a.from.port, a.to.port)
                }
            }
        }
        let cls = if matches!(a.quantity, Quantity::Voltage(_)) {
            "schematic-annotation--voltage"
        } else {
            "schematic-annotation--current"
        };
        w!(out, "><path {} d=\"", Paint(r, a.color, cls, None));
        let _ = a.path(out);
        if !a.quantity.signs() {
            w!(out, "\" marker-end=\"url(#{p}-marker-arrow)");
        }
        out.push_str("\" />");
        if !a.label.is_empty() {
            let Point { x, y } = a.mark.label;
            w!(
                out,
                r#"<text class="schematic-connection-label schematic-annotation-label" {TEXT} x="{}" y="{}" text-anchor="{}" font-size="11">"#,
                N(x),
                N(y),
                a.mark.anchor
            );
            let _ = spans(out, a.label);
            out.push_str("</text>");
        }
        out.push_str("</g>");
    }
    /// Render an accessible figure or standalone SVG with optional semantic hooks.
    pub fn render(&self, r: RenderOptions<'_>) -> Result<String> {
        let max = self.options.limits.svg_output_bytes;
        let fail = || err(Limit, 0, "SVG output limit").with_subcode(Subcode::SvgByteLimit);
        if r.id_prefix.len() > max || r.description.is_some_and(|s| s.len() > max) {
            return Err(fail());
        }
        let p = self.prefix(r);
        let (full, styles) = (r.mode == Mode::Full, r.mode != Mode::Static);
        let (nodes, ports) = (full && r.nodes, full && r.ports);
        let mut defs = String::new();
        if styles {
            write_style_defs(&mut defs, &p, ports);
        }
        let (mut symbols, mut vcache) = (HashSet::new(), HashMap::<usize, (String, String)>::new());
        for (i, &m) in MARKERS[1..].iter().enumerate() {
            if self.wires.iter().any(|w| {
                let (a, b) = w.markers();
                a == m || b == m
            }) || m == "arrow" && self.annotations.iter().any(|a| !a.quantity.signs())
            {
                write_marker_def(&mut defs, &p, i);
            }
        }
        let mut body = String::with_capacity(
            (self.components.len() * if full { 640 } else { 240 } + self.wires.len() * 128 + 256)
                .min(max),
        );
        self.write_traces(&mut body, &p, r)?;
        for (i, c) in self.components.iter().enumerate() {
            let dyn_tpl;
            let static_tpl = c.is_static_template();
            let (key, vec_opt, inner) =
                if let Some((k, inn)) = static_tpl.then(|| vcache.get(&c.variant)).flatten() {
                    (k.as_str(), None, inn.as_str())
                } else {
                    let (k, v, inn) = if static_tpl {
                        generated::template(c.variant)
                    } else {
                        c.template()
                    };
                    if !k.is_empty() && symbols.insert(k.clone()) {
                        w!(&mut defs, r#"<g id="{p}-symbol-{k}">"#);
                        r.write_expanded(&mut defs, &v, c);
                        defs.push_str("</g>");
                    }
                    if !k.is_empty() && static_tpl {
                        let e = vcache.entry(c.variant).or_insert((k, inn));
                        (e.0.as_str(), None, e.1.as_str())
                    } else {
                        dyn_tpl = (k, v, inn);
                        (
                            dyn_tpl.0.as_str(),
                            Some(dyn_tpl.1.as_str()),
                            dyn_tpl.2.as_str(),
                        )
                    }
                };
            let (id, k) = (c.id, c.kind);
            body.push_str("<g class=\"schematic-component\"");
            if nodes {
                w!(
                    &mut body,
                    r#" data-node-id="{id}" data-node-kind="{k}" data-node-label="{}" data-component="{id}" data-kind="{k}" data-source-line="{}""#,
                    Esc(c.label),
                    c.line
                );
                for key in ["orientation", "fit"] {
                    if let Some(v) = get(&c.attrs, key) {
                        w!(&mut body, " data-{key}=\"{v}\"");
                    }
                }
            }
            w!(
                &mut body,
                " transform=\"translate({} {})\"",
                N(c.center.x),
                N(c.center.y)
            );
            if full {
                if !ports {
                    body.push_str(" tabindex=\"0\"");
                }
                w!(&mut body, " role=\"group\" aria-label=\"{id}, {k}");
                let txt = math_label_text(c.label);
                if !txt.is_empty() {
                    w!(&mut body, ", {}", Esc(&txt));
                }
                c.write_metadata(&mut body);
                body.push('"');
            }
            body.push('>');
            if key.is_empty() {
                body.push_str("<g");
                if styles {
                    w!(&mut body, " id=\"{p}-node-{i}-vector\"");
                }
                body.push_str(" class=\"schematic-component-vector\"");
                if c.turn != 0 {
                    w!(&mut body, " transform=\"rotate({})\"", c.turn as u16 * 90);
                }
                body.push('>');
                if let Some(v) = vec_opt {
                    r.write_expanded(&mut body, v, c);
                }
                body.push_str("</g>");
            } else {
                body.push_str("<use");
                if styles {
                    w!(&mut body, " id=\"{p}-node-{i}-vector\"");
                }
                w!(
                    &mut body,
                    r##" {} href="#{p}-symbol-{key}""##,
                    Paint(r, c.color, "schematic-component-vector", None)
                );
                if c.turn != 0 {
                    w!(&mut body, " transform=\"rotate({})\"", c.turn as u16 * 90);
                }
                body.push_str(" />");
            }
            if styles {
                w!(
                    &mut body,
                    r##"<use class="schematic-glow-layer" href="#{p}-node-{i}-vector" filter="url(#{p}-schematic-glow-filter)" aria-hidden="true" pointer-events="none" />"##
                );
            }
            r.write_expanded(&mut body, inner, c);
            let labels = c.text();
            if labels.iter().any(|l| !l.text.is_empty()) {
                if !styles {
                    w!(
                        &mut body,
                        r#"<g {TEXT} text-anchor="middle" font-size="12">"#
                    );
                }
                for (which, l) in labels.iter().enumerate() {
                    if l.text.is_empty() {
                        continue;
                    }
                    w!(
                        &mut body,
                        r#"<text class="schematic-{}" x="{}" y="{}""#,
                        if which == 0 { "designator" } else { "label" },
                        N(l.x),
                        N(l.y)
                    );
                    if l.anchor != "middle" {
                        w!(&mut body, " text-anchor=\"{}\"", l.anchor);
                    }
                    body.push('>');
                    if which == 0 {
                        body.push_str(l.text);
                    } else {
                        let _ = spans(&mut body, l.text);
                    }
                    body.push_str("</text>");
                }
                if !styles {
                    body.push_str("</g>");
                }
            }
            if ports {
                let paint = format!("{}", Paint(r, c.color, "schematic-port-hotspot", None));
                for port in c.ports() {
                    w!(
                        &mut body,
                        r#"<circle {paint} cx="{}" cy="{}" r="4" fill="transparent" stroke="transparent" stroke-width="8" vector-effect="non-scaling-stroke" pointer-events="all" data-port-id="{}" data-parent-node="{id}" tabindex="0" role="button" aria-label="{id} port {}" />"#,
                        N(port.point.x - c.center.x),
                        N(port.point.y - c.center.y),
                        Esc(port.name),
                        Esc(port.name)
                    );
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
        let (nc, nw, role) = (
            self.components.len(),
            self.wires.len(),
            if full { "group" } else { "img" },
        );
        let mut out = String::with_capacity((body.len() + defs.len() + 512).min(max));
        if !r.standalone {
            out.push_str(if full {
                r#"<figure class="schematic-frame" data-schematic>"#
            } else {
                r#"<figure class="schematic-frame">"#
            });
        }
        w!(
            &mut out,
            r#"<svg class="schematic-svg" xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}" width="{}" height="{}" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" font-family="Arial, Helvetica, 'Liberation Sans', Arimo, sans-serif""#,
            N(x),
            N(y),
            N(w),
            N(h),
            N(w),
            N(h)
        );
        if let Some(ink) = r.palette.and_then(|p| p.get("ink")) {
            w!(&mut out, " color=\"{}\"", Esc(ink));
        }
        w!(
            &mut out,
            r#" role="{role}" aria-labelledby="{p}-title {p}-description" preserveAspectRatio="xMidYMid meet"><title id="{p}-title">{}</title><desc id="{p}-description">"#,
            Esc(self.title())
        );
        match r.description {
            Some(d) => w!(&mut out, "{}", Esc(d)),
            None => w!(
                &mut out,
                "{nc} component{} and {nw} connection{}.",
                plural(nc),
                plural(nw)
            ),
        }
        out.push_str("</desc>");
        if !defs.is_empty() {
            w!(&mut out, "<defs>{defs}</defs>");
        }
        let orig = if x == 0. && y == 0. {
            String::new()
        } else {
            format!(" x=\"{}\" y=\"{}\"", N(x), N(y))
        };
        if let Some(bg) = r.palette.and_then(|p| p.get("surface")) {
            w!(
                &mut out,
                r#"<rect{orig} width="100%" height="100%" fill="{}" />"#,
                Esc(bg)
            );
        } else if styles {
            w!(
                &mut out,
                r#"<rect class="schematic-surface"{orig} width="100%" height="100%" />"#
            );
        }
        if styles {
            w!(
                &mut out,
                r#"<rect class="schematic-grid"{orig} width="100%" height="100%" fill="url(#{p}-grid)" />"#
            );
        }
        w!(&mut out, "<g class=\"schematic-vectors\">{body}</g></svg>");
        if !r.standalone {
            w!(
                &mut out,
                "<figcaption>{}</figcaption></figure>",
                Esc(self.title())
            );
        }
        if out.len() > max {
            Err(fail())
        } else {
            Ok(out)
        }
    }
}
