//! Standalone, zero-CSS, `resvg` / `usvg`-compatible SVG renderer and built-in palettes.

use super::*;
use math::{Num as N, Raw as R};
use std::fmt::Write;

/// Built-in and custom color palettes matching `@schemd/core`'s `SCHEMATIC_PALETTES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Palette<'a> {
    /// High-contrast light drafting palette (`#faf8f4` surface, `#18181b` ink).
    Light,
    /// Dark drafting palette (`#12171d` surface, `#dbe4ec` ink).
    Dark,
    /// Caller-supplied key/color pairs (e.g. `("surface", "#fff")`, `("amber", "#b45309")`).
    Custom(&'a [(&'a str, &'a str)]),
}

const LIGHT_PALETTE: &[(&str, &str)] = &[
    ("surface", "#faf8f4"),
    ("ink", "#18181b"),
    ("amber", "#b45309"),
    ("blue", "#1d4ed8"),
    ("cyan", "#0e7490"),
    ("purple", "#6d28d9"),
    ("slate", "#475569"),
    ("emerald", "#166534"),
    ("rose", "#be123c"),
];

const DARK_PALETTE: &[(&str, &str)] = &[
    ("surface", "#12171d"),
    ("ink", "#dbe4ec"),
    ("amber", "#f2b558"),
    ("blue", "#7aa8ff"),
    ("cyan", "#57d7c4"),
    ("purple", "#b490f5"),
    ("slate", "#93a4b4"),
    ("emerald", "#63d98a"),
    ("rose", "#fb7185"),
];

impl<'a> Palette<'a> {
    /// Return the underlying `(token, css_color)` slice.
    pub fn entries(self) -> &'a [(&'a str, &'a str)] {
        match self {
            Self::Light => LIGHT_PALETTE,
            Self::Dark => DARK_PALETTE,
            Self::Custom(entries) => entries,
        }
    }

    /// Look up a palette token (`"surface"`, `"ink"`, `"amber"`, `"blue"`, etc.).
    pub fn get(self, key: &str) -> Option<&'a str> {
        get(self.entries(), key)
    }

    /// Primary ink color used for text and fallback aliases.
    pub fn ink(self) -> &'a str {
        self.get("ink").unwrap_or("#18181b")
    }

    /// Optional background surface color.
    pub fn surface(self) -> Option<&'a str> {
        self.get("surface")
    }

    /// Resolve a component or wire color string to a concrete CSS color value
    /// suitable for `resvg` / `usvg` and strict CSP environments (no `var(...)`).
    pub fn resolve<'p>(self, raw: &'p str) -> &'p str
    where
        'a: 'p,
    {
        let token = raw.trim_start_matches('#');
        if raw.contains('(')
            || (raw.starts_with('#') && token.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return raw;
        }
        if let Some(c) = self.get(token) {
            return c;
        }
        if token.len() <= 32 && token.is_ascii() {
            let mut lower = [0u8; 32];
            for (dst, &src) in lower.iter_mut().zip(token.as_bytes()) {
                *dst = src.to_ascii_lowercase();
            }
            if let Ok(s) = std::str::from_utf8(&lower[..token.len()]) {
                if let Some(c) = self.get(s) {
                    return c;
                }
            }
        }
        self.ink()
    }
}

struct Writer<'a> {
    buf: &'a mut String,
    max: usize,
    line: usize,
}

impl Write for Writer<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s.len() > self.max.saturating_sub(self.buf.len()) {
            return Err(fmt::Error);
        }
        self.buf.push_str(s);
        Ok(())
    }
}

pub(crate) fn escaped(out: &mut impl fmt::Write, s: &str) -> fmt::Result {
    if s.bytes()
        .all(|b| b >= 0x20 && !matches!(b, b'&' | b'<' | b'>' | b'\'' | b'"'))
    {
        return out.write_str(s);
    }
    let mut start = 0;
    for (i, c) in s.char_indices() {
        let replacement = match c {
            '&' => "&amp;",
            '<' => "&lt;",
            '>' => "&gt;",
            '\'' => "&#39;",
            '"' => "&quot;",
            '\t' | '\n' | '\r' => continue,
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => "\u{fffd}",
            _ => continue,
        };
        out.write_str(&s[start..i])?;
        out.write_str(replacement)?;
        start = i + c.len_utf8();
    }
    out.write_str(&s[start..])
}

pub(crate) struct Esc<'a>(pub &'a str);
impl fmt::Display for Esc<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        escaped(f, self.0)
    }
}

#[inline]
fn wn(out: &mut Writer<'_>, n: f64) -> fmt::Result {
    math::write_raw(out, n + 0.)
}

#[inline]
fn wp(out: &mut Writer<'_>, x: f64, y: f64) -> fmt::Result {
    wn(out, x)?;
    out.write_char(' ')?;
    wn(out, y)
}

/// Write `snippet` while substituting `currentColor` with the concrete `paint` color,
/// with zero intermediate `String` allocations.
fn write_with_paint(out: &mut Writer<'_>, snippet: &str, paint: &str) -> fmt::Result {
    const NEEDLE: &str = "currentColor";
    let mut rest = snippet;
    while let Some(pos) = rest.find(NEEDLE) {
        out.write_str(&rest[..pos])?;
        escaped(out, paint)?;
        rest = &rest[pos + NEEDLE.len()..];
    }
    out.write_str(rest)
}

fn text_resvg(
    out: &mut Writer<'_>,
    x: f64,
    y: f64,
    anchor: &str,
    size: f64,
    fill: &str,
    s: &str,
) -> fmt::Result {
    if s.is_empty() {
        return Ok(());
    }
    out.write_str("<text x=\"")?;
    wn(out, x)?;
    out.write_str("\" y=\"")?;
    wn(out, y)?;
    out.write_str("\" text-anchor=\"")?;
    out.write_str(anchor)?;
    out.write_str("\" font-size=\"")?;
    wn(out, size)?;
    out.write_str("\" stroke=\"none\" fill=\"")?;
    escaped(out, fill)?;
    out.write_str("\">")?;
    spans_resvg(out, s, size)?;
    out.write_str("</text>")
}

fn art<'a>(c: &Component<'_>, cache: &'a mut [Option<String>]) -> &'a str {
    cache[c.variant].get_or_insert_with(|| {
        let mut glyph = String::new();
        generated::compact_art(c.variant, &mut glyph);
        glyph
    })
}

/// A quantum gate with rows for its parameter, phase and matrix.
fn quantum(
    out: &mut Writer<'_>,
    c: &Component<'_>,
    paint: &str,
    art_cache: &mut [Option<String>],
) -> fmt::Result {
    let w = c.half.x - 23.;
    let h = c.half.y;
    write!(
        out,
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="3"/><path d="M{} 0h23M{} 0h23"/>"#,
        R(-w),
        R(-h),
        R(2. * w),
        R(2. * h),
        R(-c.half.x),
        R(w)
    )?;
    let mut y = 4. - 7.5 * c.details().count() as f64;
    let glyph = art(c, art_cache);
    let symbol = glyph
        .split_once("<text ")
        .and_then(|(_, x)| x.split_once('>'))
        .and_then(|(_, x)| x.split_once('<'))
        .map(|(s, _)| s)
        .filter(|&s| s != "VAL")
        .unwrap_or(c.label);
    text_resvg(out, 0., y, "middle", 12., paint, symbol)?;
    for row in c.details() {
        y += 15.;
        text_resvg(out, 0., y, "middle", 10., paint, row)?;
    }
    Ok(())
}

fn chip(out: &mut Writer<'_>, c: &Component<'_>, paint: &str) -> fmt::Result {
    let (w, h) = (c.half.x - 16., c.half.y - 16.);
    write!(
        out,
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="3"/>"#,
        R(-w),
        R(-h),
        R(w * 2.),
        R(h * 2.)
    )?;
    for &Pin(name, x, y, nx, ny) in c.pins.iter() {
        let (x, y) = (x as f64 / 1000., y as f64 / 1000.);
        let (u, v) = (x.max(-w).min(w), y.max(-h).min(h));
        write!(out, r#"<path d="M{} {}L{} {}"/>"#, R(x), R(y), R(u), R(v))?;
        text_resvg(
            out,
            u - 5. * nx as f64,
            v - 10. * ny as f64 + 4.,
            match nx {
                -1 => "start",
                1 => "end",
                _ => "middle",
            },
            10.,
            paint,
            name,
        )?;
    }
    text_resvg(out, 0., 4., "middle", 12., paint, c.label)
}

const UML_ROWS: [&str; 3] = ["attributes", "operations", "details"];

fn uml(out: &mut Writer<'_>, c: &Component<'_>, paint: &str) -> fmt::Result {
    let Point { x: w, y: h } = c.half;
    if let Some((outline, y, size)) = c.uml_box("") {
        out.write_str(&outline)?;
        return text_resvg(
            out,
            0.,
            y,
            "middle",
            f64::from(size),
            paint,
            if c.label.is_empty() { c.id } else { c.label },
        );
    }
    match c.kind {
        "usecase" => write!(out, r#"<ellipse rx="{}" ry="{}"/>"#, R(w), R(h))?,
        "lifeline" => write!(
            out,
            r#"<rect x="{}" y="{}" width="{}" height="32"/><path stroke-dasharray="6 5" d="M0 {}V{}"/>"#,
            R(-w),
            R(-h),
            R(w * 2.),
            R(32. - h),
            R(h)
        )?,
        _ => write!(
            out,
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="3"/>"#,
            R(-w),
            R(-h),
            R(w * 2.),
            R(h * 2.)
        )?,
    }
    let mut y = 20. - h;
    if let Some(st) = c.option("stereotype") {
        text_resvg(out, 0., y, "middle", 11., paint, st)?;
        y += 15.;
    }
    text_resvg(
        out,
        0.,
        y,
        "middle",
        12.,
        paint,
        if c.label.is_empty() { c.id } else { c.label },
    )?;
    for k in UML_ROWS {
        if let Some(rows) = c.option(k) {
            y += 8.;
            write!(out, r#"<path d="M{} {}H{}"/>"#, R(-w), R(y), R(w))?;
            for row in rows.split(';').map(str::trim).filter(|r| !r.is_empty()) {
                y += 16.;
                text_resvg(out, 6. - w, y, "start", 11., paint, row)?;
            }
        }
    }
    Ok(())
}

fn component(
    out: &mut Writer<'_>,
    c: &Component<'_>,
    palette: Palette<'_>,
    art_cache: &mut [Option<String>],
) -> fmt::Result {
    out.line = c.line;
    let paint = palette.resolve(c.color);
    let ink = palette.ink();
    out.write_str("<g data-id=\"")?;
    out.write_str(c.id)?;
    out.write_str("\" transform=\"translate(")?;
    wp(out, c.center.x, c.center.y)?;
    out.write_str(")\" stroke=\"")?;
    escaped(out, paint)?;
    out.write_str("\">")?;
    if c.turn != 0 {
        write!(out, r#"<g transform="rotate({})">"#, u16::from(c.turn) * 90)?;
    }
    if c.family == Family::Uml
        && (matches!(c.pins, Cow::Owned(_))
            || c.option("stereotype").is_some()
            || UML_ROWS.into_iter().any(|k| c.option(k).is_some()))
    {
        uml(out, c, paint)?;
    } else if c.kind == "ic" {
        chip(out, c, paint)?;
    } else if c.details().next().is_some() {
        quantum(out, c, paint, art_cache)?;
    } else {
        // Counted symbols keep only their letters in the stored artwork.
        const PLAIN: shape::Pen = shape::Pen {
            line: "",
            solid: r#" fill="currentColor" stroke="none""#,
            end: "/>",
        };
        if let Some((_, vector)) = c.shape(&PLAIN) {
            write_with_paint(out, &vector, paint)?;
        }
        let glyph = if c.kind == "cphase" {
            ""
        } else {
            art(c, art_cache)
        };
        if let Some((left, right)) = glyph.split_once(">VAL<") {
            write_with_paint(out, left, paint)?;
            out.write_char('>')?;
            spans_resvg(out, if c.label.is_empty() { c.id } else { c.label }, 12.)?;
            out.write_char('<')?;
            write_with_paint(out, right, paint)?;
        } else {
            write_with_paint(out, glyph, paint)?;
        }
    }
    if c.turn != 0 {
        out.write_str("</g>")?;
    }
    if c.family == Family::Digital && c.option("standard") == Some("iec") {
        let sign = match c.kind {
            "and" | "nand" => "&",
            "or" | "nor" => "≥1",
            "not" => "1",
            _ => "=1",
        };
        text_resvg(out, 0., 4., "middle", 14., paint, sign)?;
    }
    if let Some(name) = if c.kind == "cphase" {
        Some("P")
    } else {
        c.option("operator")
    } {
        for p in c.pins.iter().filter(|p| p.0.starts_with("target")) {
            let Point { x, y } = Point {
                x: 0.,
                y: f64::from(p.2) / 1000.,
            }
            .rotate(c.turn);
            text_resvg(out, x, y + 3.5, "middle", 10., paint, name)?;
        }
    }
    for l in c.text() {
        text_resvg(out, l.x, l.y, l.anchor, 12., ink, l.text)?;
    }
    out.write_str("</g>")
}

fn marker(out: &mut Writer<'_>, p: Point, q: Point, kind: &str, paint: &str) -> fmt::Result {
    let (body, fill) = match kind {
        "dot" => (r#"<circle r="3""#, true),
        "arrow" => (r#"<path d="M0 0L-9 -4V4Z""#, true),
        "open-arrow" => (r#"<path d="M-9 -4L0 0L-9 4""#, false),
        "triangle" => (r#"<path d="M0 0L-11 -6V6Z""#, false),
        "diamond" => (r#"<path d="M0 0L-7 -4L-14 0L-7 4Z""#, false),
        "diamond-filled" => (r#"<path d="M0 0L-7 -4L-14 0L-7 4Z""#, true),
        _ => return Ok(()),
    };
    let angle = milli((p.y - q.y).atan2(p.x - q.x).to_degrees());
    write!(
        out,
        r#"<g transform="translate({} {}) rotate({})">{body}"#,
        R(p.x),
        R(p.y),
        N(angle)
    )?;
    if fill {
        write!(out, r#" stroke="none" fill="{}"/></g>"#, Esc(paint))
    } else {
        out.write_str(r#" fill="none"/></g>"#)
    }
}

fn wire(out: &mut Writer<'_>, w: &Wire<'_>, palette: Palette<'_>) -> fmt::Result {
    out.line = w.line;
    let paint = palette.resolve(w.color);
    let ink = palette.ink();
    write!(out, r#"<g stroke="{}"><path "#, Esc(paint))?;
    let relation = w.option("relation").unwrap_or("");
    if w.option("stroke") == Some("dashed")
        || w.option("stroke").is_none()
            && matches!(
                relation,
                "dependency" | "realization" | "return" | "include" | "extend"
            )
    {
        out.write_str("stroke-dasharray=\"6 5\" ")?;
    }
    if w.option("width").is_some() {
        out.write_str("stroke-width=\"3\" ")?;
    }
    let p = &w.points;
    out.write_str("d=\"M")?;
    wp(out, p[0].x, p[0].y)?;
    let mut bridges = w.bridges.iter().peekable();
    for (i, v) in p.iter().enumerate().skip(1) {
        let d = if v.y > p[i - 1].y { 5. } else { -5. };
        while bridges.peek().is_some_and(|b| b.0 == i - 1) {
            let (_, center) = bridges.next().unwrap();
            write!(
                out,
                "V{}a5 5 0 0 {} 0 {}",
                N(center.y - d),
                u8::from(d > 0.),
                R(2. * d)
            )?;
        }
        out.write_char(if w.curve == Curve::Bezier {
            if i == 1 { 'C' } else { ' ' }
        } else {
            'L'
        })?;
        wp(out, v.x, v.y)?;
    }
    out.write_str("\"/>")?;
    let last = p.len() - 1;
    let dot = |out: &mut Writer<'_>, j: Point| {
        write!(
            out,
            r#"<circle cx="{}" cy="{}" r="3" stroke="none" fill="{}"/>"#,
            R(j.x),
            R(j.y),
            Esc(paint)
        )
    };
    if let Some(branch) = w.trunk {
        dot(out, p[if branch == Branch::Start { 0 } else { last }])?;
    }
    for &j in &w.joins {
        dot(out, j)?;
    }
    if last > 0 {
        let (ms, me) = w.markers();
        marker(out, p[0], p[1], ms, paint)?;
        marker(out, p[last], p[last - 1], me, paint)?;
    }
    if let Some(s) = w.label() {
        let pt = w.label_point();
        text_resvg(out, pt.x, pt.y - 7., "middle", 11., ink, s)?;
    }
    out.write_str("</g>")
}

impl Annotation<'_> {
    /// Path data of the arrow shaft, or of the plus and minus signs.
    pub(crate) fn path(&self, out: &mut impl fmt::Write) -> fmt::Result {
        let Mark {
            start: p, end: q, ..
        } = self.mark;
        if !self.quantity.signs() {
            return write!(out, "M {} {} L {} {}", R(p.x), R(p.y), R(q.x), R(q.y));
        }
        write!(
            out,
            "M {} {} H {} M {} {} V {} M {} {} H {}",
            N(p.x - 4.),
            N(p.y),
            N(p.x + 4.),
            N(p.x),
            N(p.y - 4.),
            N(p.y + 4.),
            N(q.x - 4.),
            N(q.y),
            N(q.x + 4.)
        )
    }
}
fn reference(out: &mut Writer<'_>, a: &Annotation<'_>, palette: Palette<'_>) -> fmt::Result {
    out.line = a.line;
    let paint = palette.resolve(a.color);
    out.write_str("<g stroke=\"")?;
    escaped(out, paint)?;
    out.write_str("\"><path d=\"")?;
    a.path(out)?;
    out.write_str("\"/>")?;
    let Mark {
        start,
        end,
        label,
        anchor,
        ..
    } = a.mark;
    if !a.quantity.signs() {
        marker(out, end, start, "arrow", paint)?;
    }
    text_resvg(out, label.x, label.y, anchor, 11., palette.ink(), a.label)?;
    out.write_str("</g>")
}

impl Document<'_> {
    /// Standalone `resvg` / `usvg`-compatible SVG using the default light palette
    /// (transparent background, no CSS variables, no `<style>`, no `currentColor`).
    pub fn to_svg(&self) -> Result<String> {
        let mut s = String::new();
        self.render_into(&mut s)?;
        Ok(s)
    }

    /// Reuse the caller's allocation for standalone `resvg`-compatible SVG output.
    /// A budget error clears partial output.
    pub fn render_into(&self, buf: &mut String) -> Result<()> {
        self.render_standalone_into(Palette::Light, false, buf)
    }

    /// Render a strictly `resvg` / `usvg`-compatible standalone SVG with an explicit
    /// [`Palette`] (including its background surface rect, resolved concrete colors,
    /// inline wire markers, and numeric user-unit text sizing).
    pub fn to_resvg_svg(&self, palette: Palette<'_>) -> Result<String> {
        let mut s = String::new();
        self.render_resvg_into(palette, &mut s)?;
        Ok(s)
    }

    /// Reuse the caller's allocation for strictly `resvg` / `usvg`-compatible SVG output.
    pub fn render_resvg_into(&self, palette: Palette<'_>, buf: &mut String) -> Result<()> {
        self.render_standalone_into(palette, true, buf)
    }

    fn render_standalone_into(
        &self,
        palette: Palette<'_>,
        include_surface: bool,
        buf: &mut String,
    ) -> Result<()> {
        buf.clear();
        let estimate = self.components.len() * 192 + self.wires.len() * 96 + 256;
        buf.reserve(estimate.min(self.options.limits.svg_output_bytes));
        let mut writer = Writer {
            buf,
            max: self.options.limits.svg_output_bytes,
            line: 1,
        };
        if self.draw(&mut writer, palette, include_surface).is_err() {
            writer.buf.clear();
            return Err(
                err(Limit, writer.line, "SVG byte limit").with_subcode(Subcode::SvgByteLimit)
            );
        }
        Ok(())
    }

    fn draw(
        &self,
        out: &mut Writer<'_>,
        palette: Palette<'_>,
        include_surface: bool,
    ) -> fmt::Result {
        let Sheet {
            x,
            y,
            width,
            height,
        } = self.sheet;
        write!(
            out,
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}" width="{}" height="{}" fill="none" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" font-family="Arial, Helvetica, sans-serif" font-size="12"><title>"#,
            N(x),
            N(y),
            N(width),
            N(height),
            N(width),
            N(height)
        )?;
        escaped(out, self.title())?;
        out.write_str("</title>")?;
        if include_surface {
            if let Some(bg) = palette.surface() {
                write!(
                    out,
                    r#"<rect x="{}" y="{}" width="{}" height="{}" stroke="none" fill=""#,
                    N(x),
                    N(y),
                    N(width),
                    N(height)
                )?;
                escaped(out, bg)?;
                out.write_str("\"/>")?;
            }
        }
        for w in self.paint_order().into_iter().map(|i| &self.wires[i]) {
            wire(out, w, palette)?;
        }
        let mut art_cache = vec![None; VARIANTS.len()];
        for c in &self.components {
            component(out, c, palette, &mut art_cache)?;
        }
        for a in &self.annotations {
            reference(out, a, palette)?;
        }
        out.write_str("</svg>")
    }
}
