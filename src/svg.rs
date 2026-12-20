use super::*;
use std::fmt::Write;

struct Writer<'a> {
    buf: &'a mut String,
    max: usize,
    line: usize,
}
impl Write for Writer<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s.len() > self.max - self.buf.len() {
            return Err(fmt::Error);
        }
        self.buf.push_str(s);
        Ok(())
    }
}
fn escaped(out: &mut Writer<'_>, s: &str) -> fmt::Result {
    let mut start = 0;
    for (i, c) in s.char_indices() {
        let replacement = match c {
            '&' => "&amp;",
            '<' => "&lt;",
            '>' => "&gt;",
            '"' => "&quot;",
            '\t' | '\n' | '\r' => continue,
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => "�",
            _ => continue,
        };
        out.write_str(&s[start..i])?;
        out.write_str(replacement)?;
        start = i + c.len_utf8()
    }
    out.write_str(&s[start..])
}
// A bounded, non-recursive TeX subset. Unknown commands remain visible.
fn math(out: &mut Writer<'_>, mut s: &str, scripts: bool) -> fmt::Result {
    while !s.is_empty() {
        let Some(i) = s.find(|c| c == '\\' || scripts && matches!(c, '_' | '^')) else {
            return escaped(out, s);
        };
        escaped(out, &s[..i])?;
        let op = s.as_bytes()[i];
        s = &s[i + 1..];
        let Some(first) = s.chars().next() else {
            return out.write_char(op as char);
        };
        if op == b'\\' {
            let n = s.bytes().take_while(u8::is_ascii_alphabetic).count();
            if n == 0 {
                escaped(out, &s[..first.len_utf8()])?;
                s = &s[first.len_utf8()..];
                continue;
            }
            let (cmd, rest) = s.split_at(n);
            s = rest;
            if let Some(glyph) = generated::symbol(cmd) {
                out.write_str(glyph)?
            } else if let Some((inner, rest)) = s
                .strip_prefix('{')
                .and_then(|x| x.split_once('}'))
                .filter(|_| matches!(cmd, "mathrm" | "text" | "rm"))
            {
                escaped(out, inner)?;
                s = rest
            } else {
                out.write_char('\\')?;
                out.write_str(cmd)?
            }
        } else {
            let token = if first == '{' {
                let Some((inner, rest)) = s[1..].split_once('}') else {
                    out.write_char(op as char)?;
                    return escaped(out, s);
                };
                s = rest;
                inner
            } else {
                let n = if first == '\\' {
                    1 + s[1..].bytes().take_while(u8::is_ascii_alphabetic).count()
                } else {
                    first.len_utf8()
                };
                let (head, rest) = s.split_at(n);
                s = rest;
                head
            };
            write!(
                out,
                "<tspan baseline-shift=\"{}\" font-size=\"75%\">",
                if op == b'^' { "super" } else { "sub" }
            )?;
            math(out, token, false)?;
            out.write_str("</tspan>")?;
        }
    }
    Ok(())
}
fn color(out: &mut Writer<'_>, s: &str) -> fmt::Result {
    let token = s.trim_start_matches('#');
    let fallback = match token {
        "amber" => "#984913",
        "blue" => "#245897",
        "cyan" => "#076673",
        "purple" => "#74478a",
        "emerald" => "#21694f",
        "slate" => "#505b67",
        "rose" => "#a32749",
        _ => "currentColor",
    };
    if s.contains('(') || s.starts_with('#') && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        escaped(out, s)
    } else {
        write!(out, "var(--schematic-color-{token},{fallback})")
    }
}
fn text(out: &mut Writer<'_>, x: f64, y: f64, anchor: &str, s: &str) -> fmt::Result {
    if s.is_empty() {
        return Ok(());
    }
    write!(
        out,
        r#"<text x="{x}" y="{y}" text-anchor="{anchor}" stroke="none" fill="currentColor">"#
    )?;
    math(out, s, true)?;
    out.write_str("</text>")
}
fn art(c: &Component<'_>) -> &'static str {
    generated::ART[generated::GLYPH[c.variant] as usize]
}
fn quantum(out: &mut Writer<'_>, c: &Component<'_>) -> fmt::Result {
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
        text(out, 0., y, "middle", symbol)?;
        out.write_str(r#"<g font-size="10">"#)?;
        for row in c.details() {
            y += 15.;
            text(out, 0., y, "middle", row)?
        }
        return out.write_str("</g>");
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
                write!(out, r#"<circle cy="{y}" r="5"/>"#)?
            }
            _ if control && c.option("control") == Some("classical") => write!(
                out,
                r#"<rect x="-5" y="{}" width="10" height="10" fill="currentColor"/>"#,
                y - 5.
            )?,
            _ if control || c.kind == "cz" => {
                write!(out, r#"<circle cy="{y}" r="4" fill="currentColor"/>"#)?
            }
            "controlled" | "cphase" => {
                write!(
                    out,
                    r#"<rect x="-10" y="{}" width="20" height="20" rx="2"/>"#,
                    y - 10.
                )?;
                text(
                    out,
                    0.,
                    y + 4.,
                    "middle",
                    c.option("operator").unwrap_or(""),
                )?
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
fn block(out: &mut Writer<'_>, c: &Component<'_>) -> fmt::Result {
    if c.family == Family::Quantum {
        return quantum(out, c);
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
            text(
                out,
                u - 5. * nx as f64,
                v - 10. * ny as f64 + 4.,
                match nx {
                    -1 => "start",
                    1 => "end",
                    _ => "middle",
                },
                name,
            )?
        }
    }
    text(out, 0., 4., "middle", if ic { c.label } else { c.kind })
}
fn uml(out: &mut Writer<'_>, c: &Component<'_>) -> fmt::Result {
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
        text(out, 0., y, "middle", st)?;
        y += 15.
    }
    text(
        out,
        0.,
        y,
        "middle",
        if c.label.is_empty() { c.id } else { c.label },
    )?;
    for k in ["attributes", "operations", "details"] {
        if let Some(rows) = c.option(k) {
            y += 8.;
            write!(out, r#"<path d="M{} {y}H{w}"/>"#, -w)?;
            for row in rows.split(';') {
                y += 16.;
                text(out, 6. - w, y, "start", row.trim())?
            }
        }
    }
    Ok(())
}
fn component(out: &mut Writer<'_>, c: &Component<'_>) -> fmt::Result {
    out.line = c.line;
    write!(
        out,
        r#"<g class="schematic-component" data-source-line="{}" data-id="{}" transform="translate({} {})" style="color:"#,
        c.line, c.id, c.center.x, c.center.y
    )?;
    color(out, c.color)?;
    out.write_str("\">")?;
    if c.turn != 0 {
        write!(out, r#"<g transform="rotate({})">"#, u16::from(c.turn) * 90)?
    }
    if c.family == Family::Uml
        && (matches!(c.pins, Cow::Owned(_)) || c.option("stereotype").is_some())
    {
        uml(out, c)?
    } else if matches!(c.pins, Cow::Owned(_)) || c.option("operator").is_some() {
        block(out, c)?
    } else {
        let art = art(c);
        if let Some((left, right)) = art.split_once(">VAL<") {
            out.write_str(left)?;
            out.write_char('>')?;
            math(out, if c.label.is_empty() { c.id } else { c.label }, true)?;
            out.write_char('<')?;
            out.write_str(right)?
        } else {
            out.write_str(art)?
        }
    }
    if c.turn != 0 {
        out.write_str("</g>")?
    }
    for l in c.text() {
        text(out, l.x, l.y, l.anchor, l.text)?
    }
    out.write_str("</g>")
}
fn marker(out: &mut Writer<'_>, p: Point, q: Point, kind: &str) -> fmt::Result {
    let shape = match kind {
        "dot" => r#"<circle r="3" fill="currentColor"/>"#,
        "arrow" => r#"<path d="M0 0L-9 -4V4Z" fill="currentColor"/>"#,
        "open-arrow" => r#"<path d="M-9 -4L0 0L-9 4"/>"#,
        "triangle" => r#"<path d="M0 0L-11 -6V6Z"/>"#,
        "diamond" => r#"<path d="M0 0L-7 -4L-14 0L-7 4Z"/>"#,
        "diamond-filled" => r#"<path d="M0 0L-7 -4L-14 0L-7 4Z" fill="currentColor"/>"#,
        _ => return Ok(()),
    };
    write!(
        out,
        r#"<g transform="translate({} {}) rotate({})">{shape}</g>"#,
        p.x,
        p.y,
        (p.y - q.y).atan2(p.x - q.x).to_degrees()
    )
}
fn wire(out: &mut Writer<'_>, w: &Wire<'_>) -> fmt::Result {
    out.line = w.line;
    write!(
        out,
        r#"<g class="schematic-wire" data-source-line="{}" style="color:"#,
        w.line
    )?;
    color(out, w.color)?;
    out.write_str("\"><path ")?;
    let relation = w.option("relation").unwrap_or("");
    if w.option("stroke") == Some("dashed")
        || w.option("stroke").is_none()
            && matches!(
                relation,
                "dependency" | "realization" | "return" | "include" | "extend"
            )
    {
        out.write_str("stroke-dasharray=\"6 5\" ")?
    }
    if w.option("width").is_some() {
        out.write_str("stroke-width=\"3\" ")?
    }
    let p = &w.points;
    write!(out, "d=\"M{} {}", p[0].x, p[0].y)?;
    let mut bridges = w.bridges.iter().peekable();
    for (i, v) in p.iter().enumerate().skip(1) {
        let d = if v.y > p[i - 1].y { 5. } else { -5. };
        while bridges.peek().is_some_and(|b| b.0 == i - 1) {
            let (_, center) = bridges.next().unwrap();
            write!(
                out,
                "V{}a5 5 0 0 {} 0 {}",
                center.y - d,
                u8::from(d > 0.),
                2. * d
            )?;
        }
        let op = if w.curve == Curve::Bezier {
            if i == 1 { 'C' } else { ' ' }
        } else {
            'L'
        };
        write!(out, "{op}{} {}", v.x, v.y)?
    }
    out.write_str("\"/>")?;
    let last = p.len() - 1;
    if let Some(branch) = w.trunk {
        let j = if branch == Branch::Start {
            p[0]
        } else {
            p[last]
        };
        write!(
            out,
            r#"<circle cx="{}" cy="{}" r="3" fill="currentColor"/>"#,
            j.x, j.y
        )?;
    }
    if last > 0 {
        marker(
            out,
            p[0],
            p[1],
            w.option("marker-start").unwrap_or(match relation {
                "composition" => "diamond-filled",
                "aggregation" => "diamond",
                _ => "none",
            }),
        )?;
        marker(
            out,
            p[last],
            p[last - 1],
            w.option("marker-end").unwrap_or(match relation {
                "generalization" | "realization" => "triangle",
                "dependency" | "message" | "return" | "asynchronous" | "include" | "extend" => {
                    "open-arrow"
                }
                "synchronous" | "transition" | "control-flow" | "object-flow" => "arrow",
                _ => "none",
            }),
        )?;
    }
    if let Some(s) = w.option("label") {
        let m = p.len() / 2;
        let a = p[m.saturating_sub(1)];
        let b = p[m];
        text(out, (a.x + b.x) / 2., (a.y + b.y) / 2. - 7., "middle", s)?
    }
    out.write_str("</g>")
}
impl Document<'_> {
    /// Standalone SVG. No external fonts, stylesheets or scripts.
    pub fn to_svg(&self) -> Result<String> {
        let mut s = String::new();
        self.render_into(&mut s)?;
        Ok(s)
    }
    /// Reuse the caller's allocation. A budget error clears partial output.
    pub fn render_into(&self, buf: &mut String) -> Result<()> {
        buf.clear();
        let mut writer = Writer {
            buf,
            max: self.options.limits.svg_output_bytes,
            line: 1,
        };
        if self.draw(&mut writer).is_err() {
            writer.buf.clear();
            return Err(err(Limit, writer.line, "SVG byte limit"));
        }
        Ok(())
    }
    fn draw(&self, out: &mut Writer<'_>) -> fmt::Result {
        let Sheet {
            x,
            y,
            width,
            height,
        } = self.sheet;
        write!(
            out,
            r#"<svg xmlns="http://www.w3.org/2000/svg" class="schematic-svg" role="img" viewBox="{x} {y} {width} {height}" width="{width}" height="{height}" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" font-family="Arial,sans-serif" font-size="12"><title>"#
        )?;
        escaped(out, self.title())?;
        out.write_str("</title>")?;
        for w in &self.wires {
            wire(out, w)?
        }
        for c in &self.components {
            component(out, c)?
        }
        out.write_str("</svg>")
    }
}
