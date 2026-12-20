//! Shared label parsing, plain text, font metrics and SVG spans.
use super::*;
/// Script style of a parsed micro-math label segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    /// Normal baseline text.
    Text,
    /// Lowered subscript text (`_...`).
    Subscript,
    /// Raised superscript text (`^...`).
    Superscript,
}
/// One styled text run produced by [`parse_math_label`].
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    /// Baseline, subscript, or superscript role.
    pub kind: Script,
    /// Resolved Unicode text for this run.
    pub value: String,
    /// Relative font scale factor (e.g. `1.0` or `0.72`).
    pub scale: f64,
    /// Vertical baseline shift in ems.
    pub shift: f64,
}

fn command(s: &str) -> (&str, usize) {
    let tail = &s[1..];
    match tail.as_bytes().first() {
        Some(b'\\' | b'{' | b'}' | b'_' | b'^') => (&s[1..2], 2),
        Some(b',' | b';' | b':' | b' ') => (" ", 2),
        _ => {
            let n = tail.bytes().take_while(u8::is_ascii_alphabetic).count();
            let cmd = &tail[..n];
            let value = match cmd {
                "rm" | "text" | "mathrm" => "",
                _ => generated::symbol(cmd).unwrap_or(&s[..1 + n]),
            };
            (value, n + 1)
        }
    }
}
fn special(s: &str) -> bool {
    s.bytes()
        .any(|b| matches!(b, b'\\' | b'{' | b'}' | b'^' | b'_'))
}
/// Parse schemd micro-math syntax (Greek commands, subscripts, superscripts) into [`Segment`] runs.
#[must_use]
pub fn parse_math_label(s: &str) -> Vec<Segment> {
    let mut result: Vec<Segment> = vec![];
    let mut stack = vec![];
    let mut braces = Vec::new();
    let mut escaped = false;
    for (i, b) in s.bytes().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        match b {
            b'\\' => escaped = true,
            b'{' => {
                stack.push(braces.len());
                braces.push((i, None))
            }
            b'}' => {
                if let Some(j) = stack.pop() {
                    braces[j].1 = Some(i);
                    braces.push((i, Some(i)))
                }
            }
            _ => {}
        }
    }
    let mut contexts = vec![(s.len(), Script::Text, 1f64, 0f64)];
    let mut i = 0;
    while i < s.len() {
        let &(end, mut kind, mut scale, mut shift) = contexts.last().unwrap();
        if i >= end {
            contexts.pop();
            continue;
        }
        let mut at = &s[i..];
        let b = at.as_bytes()[0];
        let paired = |pos| {
            braces
                .binary_search_by_key(&pos, |e| e.0)
                .ok()
                .and_then(|j| braces[j].1)
        };
        if matches!(b, b'{' | b'}') && paired(i).is_some() {
            i += 1;
            continue;
        }
        let script = matches!(b, b'^' | b'_')
            && i + 1 < end
            && (!at.starts_with("_{") && !at.starts_with("^{") || paired(i + 1).is_some());
        if script {
            let sub = b == b'_';
            kind = if sub {
                Script::Subscript
            } else {
                Script::Superscript
            };
            shift += if sub { 0.35 } else { -0.55 } * scale;
            scale = (scale * 0.7).max(1e-100);
            i += 1;
            at = &s[i..];
            if at.starts_with('\\') {
                let (t, n) = command(at);
                if t.is_empty() {
                    i += n;
                    at = &s[i..];
                    if !at.starts_with('{') {
                        continue;
                    }
                }
            }
            if at.starts_with('{') {
                if let Some(j) = paired(i) {
                    contexts.push((j, kind, scale, shift));
                    i += 1;
                    continue;
                }
            }
        }
        let (value, n) = if at.starts_with('\\') {
            command(at)
        } else {
            let n = at.chars().next().unwrap().len_utf8();
            (&at[..n], n)
        };
        i += n;
        if value.is_empty() {
            continue;
        }
        if let Some(seg) = result
            .last_mut()
            .filter(|p| p.kind == kind && p.scale == scale && p.shift == shift)
        {
            seg.value.push_str(value)
        } else {
            result.push(Segment {
                kind,
                value: value.into(),
                scale,
                shift,
            })
        }
    }
    result
}
/// Flatten a micro-math label into plain Unicode text without markup.
#[must_use]
pub fn math_label_text(s: &str) -> Cow<'_, str> {
    if !special(s) {
        return Cow::Borrowed(s);
    }
    Cow::Owned(parse_math_label(s).into_iter().map(|p| p.value).collect())
}
/// Count rendered Unicode scalar glyphs in a micro-math label.
#[must_use]
pub fn math_label_glyph_length(s: &str) -> usize {
    math_label_text(s).chars().count()
}
fn measure(s: &str) -> f64 {
    const ADV:&[u8]=b"44<PPq[+99?R4944PPPPPPPPPP44RRRP~[[``[Uf`4J[Pk`f[f`[U`[v[[U444GP9PPJPP4PP..J.kPPPP9J4PJ`JJJ929R";
    let mut sum = 0u64;
    if s.is_ascii() {
        for b in s.bytes() {
            sum += ADV.get(b.wrapping_sub(32) as usize).map_or(56, |&b| b - 24) as u64
        }
    } else {
        for c in s.chars() {
            sum += match c as u32 {
                32..=126 => ADV[c as usize - 32] as u64 - 24,
                0x300..=0x36f
                | 0x1ab0..=0x1aff
                | 0x1dc0..=0x1dff
                | 0xfe00..=0xfe0f
                | 0xfe20..=0xfe2f
                | 0x200d => 0,
                0x1100..=0x115f
                | 0x2329..=0x232a
                | 0x2e80..=0xa4cf
                | 0xac00..=0xd7a3
                | 0xf900..=0xfaff
                | 0xfe10..=0xfe6f
                | 0xff00..=0xff60
                | 0x1f300..=0x1faff => 100,
                _ => generated::advance(c),
            }
        }
    }
    sum as f64 / 100.
}
/// Estimate rendered text advance width in schematic user units for a given font size.
#[must_use]
pub fn text_width(s: &str, size: f64, bold: bool) -> f64 {
    let em = if special(s) {
        parse_math_label(s)
            .iter()
            .map(|p| p.scale * measure(&p.value))
            .sum()
    } else {
        measure(s)
    };
    milli(em * size * if bold { 1.043 } else { 1. })
}
/// Round a floating-point coordinate to three decimal places (nearest 0.001).
#[must_use]
pub fn milli(n: f64) -> f64 {
    (n * 1000.).round() / 1000. + 0.
}
#[cfg(feature = "svg")]
pub(crate) fn spans(out: &mut impl fmt::Write, s: &str) -> fmt::Result {
    if !special(s) {
        return svg::escaped(out, s);
    }
    let parts = parse_math_label(s);
    if parts.len() == 1 && parts[0].kind == Script::Text && parts[0].value == s {
        return svg::escaped(out, s);
    }
    let mut prev = 0.;
    let dy = |v: f64| (v * 1e4).round() / 1e4 + 0.;
    for seg in parts {
        write!(
            out,
            r#"<tspan dy="{}em" font-size="{}%">"#,
            dy((seg.shift - prev) / seg.scale),
            (seg.scale * 1e4).round() / 100.
        )?;
        svg::escaped(out, &seg.value)?;
        out.write_str("</tspan>")?;
        prev = seg.shift
    }
    if prev != 0. {
        write!(
            out,
            r#"<tspan dy="{}em" font-size="100%"></tspan>"#,
            dy(-prev)
        )?
    }
    Ok(())
}
/// Render a micro-math label to SVG `<tspan>` markup matching `@schemd/core`.
#[cfg(feature = "svg")]
#[must_use]
pub fn render_math_label(s: &str) -> String {
    let mut buf = String::new();
    spans(&mut buf, s).unwrap();
    buf
}

/// Emit `usvg` / `resvg`-compatible `<tspan>` runs using explicit numeric `font-size`
/// and user-space `dy` offsets (no `em`/`%` units and no empty reset `<tspan>`).
#[cfg(feature = "svg")]
pub(crate) fn spans_resvg(out: &mut impl fmt::Write, s: &str, base_size: f64) -> fmt::Result {
    if !special(s) {
        return svg::escaped(out, s);
    }
    let parts = parse_math_label(s);
    if parts.len() == 1 && parts[0].kind == Script::Text && parts[0].value == s {
        return svg::escaped(out, s);
    }
    let mut prev_y = 0.0f64;
    for seg in parts {
        let size = milli(base_size * seg.scale);
        let y = seg.shift * base_size;
        let dy = milli(y - prev_y);
        if dy == 0.0 && (size - base_size).abs() < 1e-6 {
            svg::escaped(out, &seg.value)?;
        } else {
            out.write_str("<tspan")?;
            if dy != 0.0 {
                write!(out, " dy=\"{dy}\"")?;
            }
            if (size - base_size).abs() >= 1e-6 {
                write!(out, " font-size=\"{size}\"")?;
            }
            out.write_char('>')?;
            svg::escaped(out, &seg.value)?;
            out.write_str("</tspan>")?;
        }
        prev_y = y;
    }
    Ok(())
}
