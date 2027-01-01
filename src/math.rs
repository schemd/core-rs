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
        if i == end {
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
            && i + 1 < s.len()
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
                    // An unclosed brace is text on the baseline, not a script.
                    if !at.starts_with('{') || paired(i).is_none() {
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

trait Sortable {
    fn cmp(&mut self, i: usize, j: usize) -> std::cmp::Ordering;
    fn swap(&mut self, i: usize, j: usize);
}

#[inline(never)]
fn sort_dyn(n: usize, s: &mut dyn Sortable) {
    if n < 2 || (1..n).all(|i| !s.cmp(i, i - 1).is_lt()) {
        return;
    }
    for pass in 0..2 {
        for idx in (if pass == 0 { 0..n / 2 } else { 1..n }).rev() {
            let (mut r, len) = if pass == 0 {
                (idx, n)
            } else {
                s.swap(0, idx);
                (0, idx)
            };
            while 2 * r + 1 < len {
                let l = 2 * r + 1;
                let mut b = if s.cmp(r, l).is_lt() { l } else { r };
                if l + 1 < len && s.cmp(b, l + 1).is_lt() {
                    b = l + 1;
                }
                if b == r {
                    break;
                }
                s.swap(r, b);
                r = b;
            }
        }
    }
}

pub(crate) fn sort_slice<T>(s: &mut [T], cmp: impl FnMut(&T, &T) -> std::cmp::Ordering) {
    struct W<'a, T, F>(&'a mut [T], F);
    impl<T, F: FnMut(&T, &T) -> std::cmp::Ordering> Sortable for W<'_, T, F> {
        fn cmp(&mut self, i: usize, j: usize) -> std::cmp::Ordering {
            (self.1)(&self.0[i], &self.0[j])
        }
        fn swap(&mut self, i: usize, j: usize) {
            self.0.swap(i, j);
        }
    }
    sort_dyn(s.len(), &mut W(s, cmp));
}

pub(crate) fn sort_by_cached_key<T, K: Ord>(s: &mut [T], mut key: impl FnMut(&T) -> K) {
    let mut pairs: Vec<(K, usize)> = s.iter().enumerate().map(|(i, x)| (key(x), i)).collect();
    sort_slice(&mut pairs, Ord::cmp);
    for i in 0..pairs.len() {
        let mut cur = i;
        while pairs[cur].1 != i {
            let next = pairs[cur].1;
            s.swap(cur, next);
            pairs[cur].1 = cur;
            cur = next;
        }
        pairs[cur].1 = cur;
    }
}

pub(crate) fn sort_f64(v: &mut [f64]) {
    sort_slice(v, f64::total_cmp);
}

#[inline(never)]
pub(crate) fn write_scaled(
    out: &mut dyn fmt::Write,
    scaled: f64,
    scale: u64,
    fixed: bool,
) -> fmt::Result {
    if !scaled.is_finite() || scaled.abs() > 4_000_000_000_000.0 {
        let v = scaled / scale as f64 + 0.;
        return if fixed {
            write!(out, "{v:.3}")
        } else {
            write!(out, "{v}")
        };
    }
    let scaled = scaled as i64;
    let (mut buf, mut p, abs) = ([0u8; 32], 32, scaled.unsigned_abs());
    let (mut w, mut f) = (abs / scale, abs % scale);
    if fixed || f != 0 {
        let mut d = if scale == 1000 {
            3
        } else if scale == 100 {
            2
        } else {
            4
        };
        while !fixed && f % 10 == 0 {
            f /= 10;
            d -= 1;
        }
        for _ in 0..d {
            p -= 1;
            buf[p] = b'0' + (f % 10) as u8;
            f /= 10;
        }
        p -= 1;
        buf[p] = b'.';
    }
    loop {
        p -= 1;
        buf[p] = b'0' + (w % 10) as u8;
        w /= 10;
        if w == 0 {
            break;
        }
    }
    if scaled < 0 {
        p -= 1;
        buf[p] = b'-';
    }
    out.write_str(std::str::from_utf8(&buf[p..]).unwrap())
}

macro_rules! fmt_num {
    ($name:ident, $fixed:expr) => {
        pub(crate) struct $name(pub f64);
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write_scaled(f, (self.0 * 1000.).round(), 1000, $fixed)
            }
        }
    };
}
fmt_num!(Num, false);
fmt_num!(Fixed3, true);

#[cfg(feature = "svg")]
#[inline(never)]
pub(crate) fn write_raw(out: &mut dyn fmt::Write, v: f64) -> fmt::Result {
    let s = (v * 1000.).round();
    if s.abs() <= 4_000_000_000_000.0 && s / 1000. == v && !(v == 0. && v.is_sign_negative()) {
        write_scaled(out, s, 1000, false)
    } else {
        write!(out, "{v}")
    }
}

#[cfg(feature = "svg")]
pub(crate) struct Raw(pub f64);
#[cfg(feature = "svg")]
impl fmt::Display for Raw {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_raw(f, self.0)
    }
}

// Rounds like `toFixed(4)`: at a half, the part the product lost decides.
#[cfg(feature = "svg")]
fn ems(v: f64) -> f64 {
    let n = v * 1e4;
    if n.fract().abs() == 0.5 && v.mul_add(1e4, -n) * n < 0. {
        n.trunc()
    } else {
        n.round()
    }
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
    for seg in parts {
        out.write_str(r#"<tspan dy=""#)?;
        write_scaled(out, ems((seg.shift - prev) / seg.scale), 10000, false)?;
        out.write_str(r#"em" font-size=""#)?;
        write_scaled(out, (seg.scale * 1e4).round(), 100, false)?;
        out.write_str(r#"%">"#)?;
        svg::escaped(out, &seg.value)?;
        out.write_str("</tspan>")?;
        prev = seg.shift
    }
    if prev != 0. {
        out.write_str(r#"<tspan dy=""#)?;
        write_scaled(out, ems(-prev), 10000, false)?;
        out.write_str(r#"em" font-size="100%"></tspan>"#)?;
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
        let (size, y) = (milli(base_size * seg.scale), seg.shift * base_size);
        let dy = milli(y - prev_y);
        if dy == 0.0 && (size - base_size).abs() < 1e-6 {
            svg::escaped(out, &seg.value)?;
        } else {
            out.write_str("<tspan")?;
            if dy != 0.0 {
                write!(out, " dy=\"{}\"", Num(dy))?;
            }
            if (size - base_size).abs() >= 1e-6 {
                write!(out, " font-size=\"{}\"", Num(size))?;
            }
            out.write_char('>')?;
            svg::escaped(out, &seg.value)?;
            out.write_str("</tspan>")?;
        }
        prev_y = y;
    }
    Ok(())
}
