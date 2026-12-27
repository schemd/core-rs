//! Standalone, zero-CSS, `resvg` / `usvg`-compatible SVG renderer and built-in palettes.

use super::*;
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

#[inline]
fn write_num(out: &mut impl fmt::Write, n: f64) -> fmt::Result {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        write!(out, "{}", n as i64)
    } else {
        write!(out, "{n}")
    }
}

#[inline]
fn write_pair(out: &mut impl fmt::Write, x: f64, y: f64) -> fmt::Result {
    write_num(out, x)?;
    out.write_char(' ')?;
    write_num(out, y)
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
    write_num(out, x)?;
    out.write_str("\" y=\"")?;
    write_num(out, y)?;
    out.write_str("\" text-anchor=\"")?;
    out.write_str(anchor)?;
    out.write_str("\" font-size=\"")?;
    write_num(out, size)?;
    out.write_str("\" stroke=\"none\" fill=\"")?;
    escaped(out, fill)?;
    out.write_str("\">")?;
    spans_resvg(out, s, size)?;
    out.write_str("</text>")
}

fn art(c: &Component<'_>) -> &'static str {
    generated::ART[generated::GLYPH[c.variant] as usize]
}

fn quantum(out: &mut Writer<'_>, c: &Component<'_>, paint: &str) -> fmt::Result {
    if c.details().next().is_some() {
        let w = c.half.x - 23.;
        let h = c.half.y;
        write!(
            out,
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="3"/><path d="M{} 0h23M{w} 0h23"/>"#,
            -w,
            -h,
            2. * w,
            2. * h,
            -c.half.x
        )?;
        let mut y = 4. - 7.5 * c.details().count() as f64;
        let symbol = art(c)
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
        return Ok(());
    }
    let mut top = f64::INFINITY;
    let mut bottom = f64::NEG_INFINITY;
    for (i, pin) in c.pins.iter().filter(|p| p.3 < 0).enumerate() {
        let y = pin.2 as f64 / 1000.;
        top = top.min(y);
        bottom = bottom.max(y);
        write!(out, r#"<path d="M-42 {y}H42"/>"#)?;
        let control = i < if c.kind == "cnot" {
            1
        } else {
            c.count("controls")
        };
        match c.kind {
            "delay" | "barrier" => {}
            "swap" => write!(out, r#"<path d="M-6 {}l12 12m0 -12l-12 12"/>"#, y - 6.)?,
            _ if control && c.option("control") == Some("negative") => {
                write!(out, r#"<circle cy="{y}" r="5"/>"#)?;
            }
            _ if control && c.option("control") == Some("classical") => {
                write!(
                    out,
                    r#"<rect x="-5" y="{}" width="10" height="10" fill=""#,
                    y - 5.
                )?;
                escaped(out, paint)?;
                out.write_str("\"/>")?;
            }
            _ if control || c.kind == "cz" => {
                write!(out, r#"<circle cy="{y}" r="4" fill=""#)?;
                escaped(out, paint)?;
                out.write_str("\"/>")?;
            }
            "controlled" | "cphase" => {
                write!(
                    out,
                    r#"<rect x="-10" y="{}" width="20" height="20" rx="2"/>"#,
                    y - 10.
                )?;
                text_resvg(
                    out,
                    0.,
                    y + 4.,
                    "middle",
                    12.,
                    paint,
                    c.option("operator").unwrap_or(""),
                )?;
            }
            _ => write!(
                out,
                r#"<circle cy="{y}" r="10"/><path d="M0 {}v14"/>"#,
                y - 7.
            )?,
        }
    }
    match c.kind {
        "barrier" => write!(
            out,
            r#"<path stroke-dasharray="4 3" d="M0 {}V{}"/>"#,
            top - 8.,
            bottom + 8.
        ),
        "delay" => write!(
            out,
            r#"<rect x="-12" y="{}" width="24" height="{}" rx="2"/>"#,
            top - 7.,
            bottom - top + 14.
        ),
        _ => write!(out, r#"<path d="M0 {top}V{bottom}"/>"#),
    }
}

fn block(out: &mut Writer<'_>, c: &Component<'_>, paint: &str) -> fmt::Result {
    if c.family == Family::Quantum {
        return quantum(out, c, paint);
    }
    let ic = c.kind == "ic";
    let classical = c.family == Family::Digital && c.option("standard").is_some();
    let w = c.half.x - 16.;
    let h = if classical { c.half.y } else { c.half.y - 16. };
    write!(
        out,
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="3"/>"#,
        -w,
        -h,
        w * 2.,
        h * 2.
    )?;
    for &Pin(name, x, y, nx, ny) in c.pins.iter() {
        let (x, y) = (x as f64 / 1000., y as f64 / 1000.);
        let (u, v) = (x.clamp(-w, w), y.clamp(-h, h));
        write!(out, r#"<path d="M{x} {y}L{u} {v}"/>"#)?;
        if ic {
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
    }
    text_resvg(
        out,
        0.,
        4.,
        "middle",
        12.,
        paint,
        if ic { c.label } else { c.kind },
    )
}

fn uml(out: &mut Writer<'_>, c: &Component<'_>, paint: &str) -> fmt::Result {
    let Point { x: w, y: h } = c.half;
    match c.kind {
        "usecase" => write!(out, r#"<ellipse rx="{w}" ry="{h}"/>"#)?,
        "lifeline" => write!(
            out,
            r#"<rect x="{}" y="{}" width="{}" height="32"/><path stroke-dasharray="6 5" d="M0 {}V{h}"/>"#,
            -w,
            -h,
            w * 2.,
            32. - h
        )?,
        _ => write!(
            out,
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="3"/>"#,
            -w,
            -h,
            w * 2.,
            h * 2.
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
    for k in ["attributes", "operations", "details"] {
        if let Some(rows) = c.option(k) {
            y += 8.;
            write!(out, r#"<path d="M{} {y}H{w}"/>"#, -w)?;
            for row in rows.split(';') {
                y += 16.;
                text_resvg(out, 6. - w, y, "start", 11., paint, row.trim())?;
            }
        }
    }
    Ok(())
}

fn component(out: &mut Writer<'_>, c: &Component<'_>, palette: Palette<'_>) -> fmt::Result {
    out.line = c.line;
    let paint = palette.resolve(c.color);
    let ink = palette.ink();
    out.write_str("<g data-id=\"")?;
    out.write_str(c.id)?;
    out.write_str("\" transform=\"translate(")?;
    write_pair(out, c.center.x, c.center.y)?;
    out.write_str(")\" stroke=\"")?;
    escaped(out, paint)?;
    out.write_str("\">")?;
    if c.turn != 0 {
        write!(out, r#"<g transform="rotate({})">"#, u16::from(c.turn) * 90)?;
    }
    if c.family == Family::Uml
        && (matches!(c.pins, Cow::Owned(_)) || c.option("stereotype").is_some())
    {
        uml(out, c, paint)?;
    } else if matches!(c.pins, Cow::Owned(_)) || c.option("operator").is_some() {
        block(out, c, paint)?;
    } else {
        let glyph = art(c);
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
    for l in c.text() {
        text_resvg(out, l.x, l.y, l.anchor, 12., ink, l.text)?;
    }
    out.write_str("</g>")
}

fn marker(out: &mut Writer<'_>, p: Point, q: Point, kind: &str, paint: &str) -> fmt::Result {
    if !matches!(
        kind,
        "dot" | "arrow" | "open-arrow" | "triangle" | "diamond" | "diamond-filled"
    ) {
        return Ok(());
    }
    let angle = milli((p.y - q.y).atan2(p.x - q.x).to_degrees());
    write!(
        out,
        r#"<g transform="translate({} {}) rotate({angle})">"#,
        p.x, p.y
    )?;
    match kind {
        "dot" => {
            out.write_str(r#"<circle r="3" stroke="none" fill=""#)?;
            escaped(out, paint)?;
            out.write_str("\"/>")?;
        }
        "arrow" => {
            out.write_str(r#"<path d="M0 0L-9 -4V4Z" stroke="none" fill=""#)?;
            escaped(out, paint)?;
            out.write_str("\"/>")?;
        }
        "open-arrow" => out.write_str(r#"<path d="M-9 -4L0 0L-9 4" fill="none"/>"#)?,
        "triangle" => out.write_str(r#"<path d="M0 0L-11 -6V6Z" fill="none"/>"#)?,
        "diamond" => out.write_str(r#"<path d="M0 0L-7 -4L-14 0L-7 4Z" fill="none"/>"#)?,
        "diamond-filled" => {
            out.write_str(r#"<path d="M0 0L-7 -4L-14 0L-7 4Z" stroke="none" fill=""#)?;
            escaped(out, paint)?;
            out.write_str("\"/>")?;
        }
        _ => {}
    }
    out.write_str("</g>")
}

fn wire(out: &mut Writer<'_>, w: &Wire<'_>, palette: Palette<'_>) -> fmt::Result {
    out.line = w.line;
    let paint = palette.resolve(w.color);
    let ink = palette.ink();
    out.write_str("<g stroke=\"")?;
    escaped(out, paint)?;
    out.write_str("\"><path ")?;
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
    write_pair(out, p[0].x, p[0].y)?;
    let mut bridges = w.bridges.iter().peekable();
    for (i, v) in p.iter().enumerate().skip(1) {
        let d = if v.y > p[i - 1].y { 5. } else { -5. };
        while bridges.peek().is_some_and(|b| b.0 == i - 1) {
            let (_, center) = bridges.next().unwrap();
            out.write_char('V')?;
            write_num(out, center.y - d)?;
            write!(out, "a5 5 0 0 {} 0 ", u8::from(d > 0.))?;
            write_num(out, 2. * d)?;
        }
        let op = if w.curve == Curve::Bezier {
            if i == 1 { 'C' } else { ' ' }
        } else {
            'L'
        };
        out.write_char(op)?;
        write_pair(out, v.x, v.y)?;
    }
    out.write_str("\"/>")?;
    let last = p.len() - 1;
    if let Some(branch) = w.trunk {
        let j = if branch == Branch::Start {
            p[0]
        } else {
            p[last]
        };
        out.write_str("<circle cx=\"")?;
        write_num(out, j.x)?;
        out.write_str("\" cy=\"")?;
        write_num(out, j.y)?;
        out.write_str("\" r=\"3\" stroke=\"none\" fill=\"")?;
        escaped(out, paint)?;
        out.write_str("\"/>")?;
    }
    for &j in &w.joins {
        out.write_str("<circle cx=\"")?;
        write_num(out, j.x)?;
        out.write_str("\" cy=\"")?;
        write_num(out, j.y)?;
        out.write_str("\" r=\"3\" stroke=\"none\" fill=\"")?;
        escaped(out, paint)?;
        out.write_str("\"/>")?;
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
            return write!(out, "M {} {} L {} {}", p.x, p.y, q.x, q.y);
        }
        write!(
            out,
            "M {} {} H {} M {} {} V {} M {} {} H {}",
            milli(p.x - 4.),
            p.y,
            milli(p.x + 4.),
            p.x,
            milli(p.y - 4.),
            milli(p.y + 4.),
            milli(q.x - 4.),
            q.y,
            milli(q.x + 4.)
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
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{x} {y} {width} {height}" width="{width}" height="{height}" fill="none" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" font-family="Arial, Helvetica, sans-serif" font-size="12"><title>"#
        )?;
        escaped(out, self.title())?;
        out.write_str("</title>")?;
        if include_surface {
            if let Some(bg) = palette.surface() {
                write!(
                    out,
                    r#"<rect x="{x}" y="{y}" width="{width}" height="{height}" stroke="none" fill=""#
                )?;
                escaped(out, bg)?;
                out.write_str("\"/>")?;
            }
        }
        for w in &self.wires {
            wire(out, w, palette)?;
        }
        for c in &self.components {
            component(out, c, palette)?;
        }
        for a in &self.annotations {
            reference(out, a, palette)?;
        }
        out.write_str("</svg>")
    }
}
