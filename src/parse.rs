use super::*;
use layout::{Place, Relation};
use net::Link;

fn pow10(mut n: u32) -> f64 {
    let (mut r, mut b) = (1.0f64, 10.0f64);
    while n > 0 {
        if n & 1 != 0 {
            r *= b;
        }
        b *= b;
        n >>= 1;
    }
    r
}

pub(crate) fn ident(s: &str, port: bool) -> bool {
    let bytes = s.as_bytes();
    bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_') || (port && b == b'+'))
}
fn parse_num(s: &str, css: bool) -> Option<f64> {
    let b = s.as_bytes();
    let neg = b.first() == Some(&b'-');
    let mut i = usize::from(neg || (css && b.first() == Some(&b'+')));
    let (mut mant, mut sig, mut exp) = (0u64, 0u32, 0i32);
    let mut digits = |i: &mut usize, frac: bool| {
        let start = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            let d = u64::from(b[*i] - b'0');
            if sig < 18 {
                if sig > 0 || d != 0 {
                    mant = mant * 10 + d;
                    sig += 1;
                }
                if frac {
                    exp = exp.saturating_sub(1);
                }
            } else if !frac {
                exp = exp.saturating_add(1);
            }
            *i += 1;
        }
        *i > start
    };
    let has_int = digits(&mut i, false);
    if !css && !has_int {
        return None;
    }
    let has_frac = if b.get(i) == Some(&b'.') {
        i += 1;
        let ok = digits(&mut i, true);
        if !css && !ok {
            return None;
        }
        ok
    } else {
        false
    };
    if !has_int && !has_frac {
        return None;
    }
    if css && matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        let en = b.get(i) == Some(&b'-');
        i += usize::from(matches!(b.get(i), Some(b'+' | b'-')));
        let (es, mut e) = (i, 0i32);
        while i < b.len() && b[i].is_ascii_digit() {
            e = e.saturating_mul(10).saturating_add(i32::from(b[i] - b'0'));
            i += 1;
        }
        if i == es {
            return None;
        }
        exp = exp.saturating_add(if en { -e } else { e });
    }
    if i != b.len() {
        return None;
    }
    let mut val = mant as f64;
    if val != 0.0 && exp != 0 {
        let p = pow10(exp.unsigned_abs());
        val = if exp < 0 { val / p } else { val * p };
    }
    val.is_finite().then_some(if neg { -val } else { val })
}

pub(crate) fn decimal(s: &str) -> Option<f64> {
    parse_num(s, false)
}
pub(super) fn word<'a>(s: &mut &'a str) -> &'a str {
    let end = s.find(char::is_whitespace).unwrap_or(s.len());
    let (a, b) = s.split_at(end);
    *s = b.trim_start();
    a
}
pub(super) fn quoted<'a>(s: &mut &'a str, line: usize) -> Result<&'a str> {
    let (v, tail) = s
        .strip_prefix('"')
        .and_then(|s| s.split_once('"'))
        .ok_or_else(|| err(Syntax, line, "expected a quoted string"))?;
    if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
        return Err(err(Syntax, line, "expected whitespace after quote"));
    }
    *s = tail.trim_start();
    Ok(v)
}
fn attrs(mut s: &str, line: usize, wire: bool) -> Result<Attrs<'_>> {
    let mut out = Vec::new();
    if s.is_empty() {
        return Err(err(Code::Option, line, "empty options"));
    }
    while !s.is_empty() {
        let end = s
            .find(|c: char| c == '=' || c.is_whitespace())
            .unwrap_or(s.len());
        let (mut k, rest) = s.split_at(end);
        s = rest;
        let mut v = if let Some(after) = s.strip_prefix('=') {
            s = after;
            if s.is_empty()
                || s.starts_with(char::is_whitespace)
                || wire && matches!(k, "curve" | "stroke" | "trunk")
            {
                return Err(err(Code::Option, line, "invalid option value"));
            }
            if s.starts_with('"') {
                quoted(&mut s, line)?
            } else {
                word(&mut s)
            }
        } else if wire {
            s = s.trim_start();
            let flag = k;
            k = match flag {
                "ortho" | "line" | "bezier" => "curve",
                "solid" | "dashed" => "stroke",
                "arrow" | "dot" => "marker-end",
                "trunk" => "trunk",
                v if generated::SIGNALS.contains(&v) => "signal",
                v if generated::RELATIONS.contains(&v) => "relation",
                _ => return Err(err(Code::Option, line, "invalid wire flag")),
            };
            flag
        } else {
            return Err(err(Code::Option, line, "expected key=value"));
        };
        if wire {
            let ok = match k {
                "trunk" => v == "trunk",
                "curve" => matches!(v, "ortho" | "line" | "bezier"),
                "stroke" => matches!(v, "solid" | "dashed"),
                "relation" => generated::RELATIONS.contains(&v),
                "signal" => generated::SIGNALS.contains(&v),
                "marker-start" | "marker-end" => generated::MARKERS.contains(&v),
                "net" => v.len() <= 64 && ident(v, false),
                "width" => v.parse::<u16>().is_ok_and(|n| (1..=256).contains(&n)),
                "label" => {
                    v = v.trim();
                    (1..=256).contains(&v.encode_utf16().count())
                }
                _ => false,
            };
            if !ok {
                return Err(err(Code::Option, line, "invalid wire option"));
            }
        }
        if k.is_empty() || out.len() >= 32 || get(&out, k).is_some() {
            let sub = if get(&out, k).is_some() {
                Subcode::DuplicateOption
            } else {
                Subcode::MalformedOption
            };
            return Err(err(
                Code::Option,
                line,
                format!("duplicate or invalid option '{k}'"),
            )
            .with_subcode(sub));
        }
        out.push((k, v))
    }
    Ok(out)
}
pub(super) fn valid_color(s: &str) -> bool {
    let (hash, token) = match s.strip_prefix('#') {
        Some(t) => (true, t),
        None => (false, s),
    };
    let bytes = token.as_bytes();
    if let Some(&first) = bytes.first() {
        if hash && bytes.iter().all(u8::is_ascii_hexdigit) {
            return matches!(bytes.len(), 3 | 4 | 6 | 8);
        }
        if first.is_ascii_alphabetic()
            && bytes.len() <= 64
            && bytes
                .iter()
                .all(|&b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return true;
        }
    }
    let Some((name, body)) = s.strip_suffix(')').and_then(|v| v.split_once('(')) else {
        return false;
    };
    let hsl = matches!(name, "hsl" | "hsla");
    if !(hsl || matches!(name, "rgb" | "rgba")) || body.len() > 128 {
        return false;
    }
    let comma = body.contains(',');
    if comma && body.contains('/') {
        return false;
    }
    let (main, alpha) = body
        .split_once('/')
        .map_or((body, None), |(a, b)| (a, Some(b.trim())));
    let mut parts: Vec<&str> = if comma {
        main.split(',').map(str::trim).collect()
    } else {
        main.split_whitespace().collect()
    };
    if let Some(a) = alpha {
        if parts.len() != 3 {
            return false;
        }
        parts.push(a);
    }
    if !(3..=4).contains(&parts.len()) || (!comma && parts.len() == 4 && alpha.is_none()) {
        return false;
    }
    parts.iter().enumerate().all(|(i, &v)| {
        if hsl && i == 0 {
            return ["deg", "turn", "grad", "rad", ""]
                .iter()
                .any(|s| v.strip_suffix(s).and_then(decimal).is_some());
        }
        let (n, max) = if let Some(p) = v.strip_suffix('%') {
            (p, 100.)
        } else if i == 3 {
            (v, 1.)
        } else if hsl {
            return false;
        } else {
            (v, 255.)
        };
        parse_num(n, true).is_some_and(|n| (0.0..=max).contains(&n))
    })
}
pub(super) fn tail(raw: &str, line: usize, wire: bool, ic: bool) -> Result<(&str, Attrs<'_>)> {
    let (color, options) = if let Some((color, rest)) = raw.split_once('[') {
        let body = rest
            .strip_suffix(']')
            .ok_or_else(|| err(Syntax, line, "missing ]"))?;
        (color.trim(), attrs(body.trim(), line, wire)?)
    } else {
        (raw, Vec::new())
    };
    let color = if color.is_empty() && ic {
        "slate"
    } else {
        color
    };
    if !valid_color(color) {
        let sub = if color.is_empty() {
            Subcode::MissingColor
        } else {
            Subcode::InvalidColor
        };
        return Err(
            err(Code::Option, line, if color.is_empty() { "missing color" } else { "invalid color" })
                .with_subcode(sub)
                .with_hint("use a semantic token (#amber, #blue, #cyan, #purple, #slate, #emerald) or CSS hex/rgb/hsl color"),
        );
    }
    Ok((color, options))
}
pub(super) fn endpoint(s: &str, line: usize) -> Result<(&str, &str)> {
    s.split_once('.')
        .filter(|(a, b)| ident(a, false) && ident(b, true))
        .ok_or_else(|| err(Syntax, line, "expected component.port"))
}
pub(super) fn placement<'a>(s: &mut &'a str, line: usize) -> Result<Place<'a>> {
    let bad = || err(Syntax, line, "invalid placement");
    if let Some(after_at) = s.strip_prefix("at") {
        if after_at.starts_with(char::is_whitespace) {
            let after_ws = after_at.trim_start();
            let (coords, rest) = after_ws
                .strip_prefix('(')
                .and_then(|v| v.split_once(')'))
                .ok_or_else(bad)?;
            let (x, y) = coords.split_once(',').ok_or_else(bad)?;
            let x = decimal(x.trim()).ok_or_else(bad)?;
            let y = decimal(y.trim()).ok_or_else(bad)?;
            *s = rest.trim_start();
            return Ok(Place::At(Point {
                x: milli(x),
                y: milli(y),
            }));
        }
    }
    let mut rels = Vec::new();
    loop {
        let mut rest = *s;
        let kind = word(&mut rest);
        let align = matches!(kind, "aligned-x" | "aligned-y");
        if !(align || matches!(kind, "left-of" | "right-of" | "above" | "below")) {
            break;
        }
        if align && word(&mut rest) != "with" {
            return Err(bad());
        }
        let name = word(&mut rest);
        let (id, port) = if name.contains('.') {
            let (a, b) = endpoint(name, line)?;
            (a, Some(b))
        } else {
            (name, None)
        };
        if !ident(id, false) || rels.len() == 2 {
            return Err(bad());
        }
        let mut more = rest;
        let (gap, at) = match word(&mut more) {
            "by" if !align => {
                let value = decimal(word(&mut more)).ok_or_else(bad)?;
                rest = more;
                if value < 0. {
                    return Err(err(Code::Placement, line, "negative gap")
                        .with_subcode(Subcode::PlacementNegativeGap));
                }
                (Some(value), None)
            }
            "at" if align => {
                let p = word(&mut more);
                rest = more;
                (None, Some(p))
            }
            _ => (None, None),
        };
        rels.push(Relation {
            kind,
            id,
            port,
            gap,
            at,
        });
        *s = rest;
    }
    Ok(if rels.is_empty() {
        Place::Draft
    } else {
        Place::Relative(rels)
    })
}
fn validate(o: Options<'_>) -> Result<()> {
    if o.title.trim().is_empty() || o.title.encode_utf16().count() > 512 {
        return Err(err(Code::Option, 1, "invalid title"));
    }
    if let Some((w, h)) = o.bounds {
        if !(64..=1048576).contains(&w) || !(64..=1048576).contains(&h) {
            return Err(err(Code::Option, 1, "invalid sheet bounds"));
        }
    }
    Ok(())
}
/// Parse the Markdown info string (without backticks).
pub fn parse_fence(info: &str) -> Result<Options<'_>> {
    let mut info = info.trim();
    let mut o = Options::default();
    if !matches!(word(&mut info), "schemd" | "schematic") {
        return Err(err(Syntax, 1, "expected schemd"));
    }
    if !info.is_empty() {
        for (k, v) in attrs(info, 1, false)? {
            match (k, v) {
                ("title", _) => o.title = v,
                ("bounds", "auto") => {}
                ("bounds", _) => {
                    o.bounds = Some(
                        v.split_once('x')
                            .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
                            .ok_or_else(|| err(Code::Option, 1, "invalid bounds"))?,
                    )
                }
                ("standard", "iec") => o.standard = Standard::Iec,
                ("standard", "ieee") => {}
                ("labels", "none") => o.labels = Labels::None,
                ("labels", "value") => o.labels = Labels::Value,
                ("labels", "id") => o.labels = Labels::Id,
                ("labels", "both") => {}
                _ => return Err(err(Code::Option, 1, "invalid fence option")),
            }
        }
    }
    validate(o)?;
    Ok(o)
}
enum ParsedLine<'a> {
    Empty,
    Link(Link<'a>),
    Annotation(annotations::Raw<'a>),
    Component(Component<'a>, Place<'a>),
}

fn check_source_limit(source: &str, limits: crate::Limits) -> Result<()> {
    if source.len() > limits.source_characters
        && source
            .encode_utf16()
            .take(limits.source_characters.saturating_add(1))
            .count()
            > limits.source_characters
    {
        return Err(err(Limit, 1, "source character limit"));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn parse_line<'a>(
    raw: &'a str,
    line: usize,
    options: Options<'a>,
    ids: &FastMap<&'a str, usize>,
    components_len: usize,
    links_len: usize,
    annotations_len: usize,
    terminals: usize,
) -> Result<ParsedLine<'a>> {
    let limits = options.limits;
    let mut s = raw.trim();
    if s.is_empty() || s.starts_with("//") {
        return Ok(ParsedLine::Empty);
    }
    if s.starts_with("subcircuit ") {
        return Err(
            err(Unsupported, line, "use Compiler::compile for subcircuits")
                .with_subcode(Subcode::SubcircuitError),
        );
    }
    if annotations::leads(s) {
        if annotations_len >= limits.annotations {
            return Err(err(Limit, line, "annotation limit").with_subcode(Subcode::AnnotationLimit));
        }
        return annotations::parse(raw, line).map(ParsedLine::Annotation);
    }
    let head = word(&mut s);
    if head.contains('.') && !head.contains(':') {
        if links_len >= limits.connections {
            return Err(err(Limit, line, "connection limit"));
        }
        let trimmed = raw.trim();
        let (from, to) = trimmed.split_once("->").ok_or_else(|| {
            let (c0, c1) = diagnostics::slice_span(raw, head);
            err(Syntax, line, "expected ->")
                .with_subcode(Subcode::InvalidSource)
                .with_span(c0, c1)
        })?;
        s = to.trim_start();
        let from = endpoint(from.trim(), line)?;
        let to = endpoint(word(&mut s), line)?;
        let (color, attrs) = tail(s, line, true, false)?;
        return Ok(ParsedLine::Link(Link {
            from,
            to,
            line,
            color,
            attrs,
        }));
    }
    let (kind, id) = head
        .split_once(':')
        .filter(|(k, id)| ident(k, false) && ident(id, false))
        .ok_or_else(|| {
            let (c0, c1) = diagnostics::slice_span(raw, head);
            err(Syntax, line, "expected kind:id or wire")
                .with_subcode(Subcode::InvalidSource)
                .with_span(c0, c1)
        })?;
    if components_len >= limits.components {
        return Err(err(Limit, line, "component limit"));
    }
    let def = lookup_schema(kind).ok_or_else(|| {
        let (c0, c1) = diagnostics::slice_span(raw, kind);
        let mut e = err(Reference, line, format!("unknown component kind '{kind}'"))
            .with_subcode(Subcode::UnknownKind)
            .with_span(c0, c1);
        if let Some(m) = diagnostics::closest_match(kind, KINDS.iter().copied()) {
            e = e.with_hint(format!("did you mean '{m}'?"));
        }
        e
    })?;
    if ids.contains_key(id) {
        let (c0, c1) = diagnostics::slice_span(raw, id);
        return Err(
            err(Reference, line, format!("duplicate component id '{id}'"))
                .with_subcode(Subcode::DuplicateId)
                .with_span(c0, c1),
        );
    }
    let label = if s.starts_with('"') {
        let l = quoted(&mut s, line)?;
        if l.is_empty() {
            return Err(err(Syntax, line, "empty label").with_subcode(Subcode::InvalidSource));
        }
        l
    } else {
        ""
    };
    let place = placement(&mut s, line)?;
    let (color, attrs) = tail(s, line, false, def.kind == "ic")?;
    let c = Component::new(def, id, label, line, color, attrs, options)?;
    if terminals + c.pins.len() > limits.terminals {
        return Err(err(Limit, line, "terminal limit"));
    }
    Ok(ParsedLine::Component(c, place))
}

fn compile_core<'a>(
    source: &'a str,
    options: Options<'a>,
    lines: &[usize],
    mut errors: Option<&mut Vec<Error>>,
) -> Result<Option<Document<'a>>> {
    let fail = |e: Error, errors: &mut Option<&mut Vec<Error>>| -> Result<()> {
        if let Some(list) = errors.as_deref_mut() {
            list.push(e);
            Ok(())
        } else {
            Err(e)
        }
    };
    if let Err(e) = validate(options) {
        let e = if errors.is_some() {
            e.with_subcode(Subcode::InvalidOptions)
        } else {
            e
        };
        fail(e, &mut errors)?;
        return Ok(None);
    }
    let limits = options.limits;
    if let Err(e) = check_source_limit(source, limits) {
        fail(e, &mut errors)?;
        return Ok(None);
    }
    let est = (source.len() / 72).min(4096);
    let cap = est.min(limits.components);
    let (mut components, mut places) = (Vec::with_capacity(cap), Vec::with_capacity(cap));
    let (mut links, mut raws) = (Vec::with_capacity(est.min(limits.connections)), Vec::new());
    let mut ids = FastMap::with_capacity_and_hasher(cap, Default::default());
    let mut terminals = 0usize;
    for (i, raw) in source.lines().enumerate() {
        let line = lines.get(i).copied().unwrap_or(i + 1);
        match parse_line(
            raw,
            line,
            options,
            &ids,
            components.len(),
            links.len(),
            raws.len(),
            terminals,
        ) {
            Ok(ParsedLine::Empty) => {}
            Ok(ParsedLine::Link(link)) => links.push(link),
            Ok(ParsedLine::Annotation(raw)) => raws.push(raw),
            Ok(ParsedLine::Component(c, place)) => {
                terminals += c.pins.len();
                ids.insert(c.id, components.len());
                components.push(c);
                places.push(place);
            }
            Err(e) => fail(e, &mut errors)?,
        }
    }
    if components.is_empty() {
        if errors.as_deref().is_none_or(Vec::is_empty) {
            fail(
                err(Syntax, 1, "missing component").with_subcode(Subcode::EmptyDocument),
                &mut errors,
            )?;
        }
        return Ok(None);
    }
    if let Some(list) = errors.as_deref_mut().filter(|l| !l.is_empty()) {
        for link in &links {
            for end in [link.from, link.to] {
                list.extend(net::resolve(&components, &ids, end, link.line).err())
            }
        }
        for r in &raws {
            let (from, to) = (
                net::resolve(&components, &ids, r.from, r.line),
                net::resolve(&components, &ids, r.to, r.line),
            );
            list.extend(from.as_ref().err().cloned());
            list.extend(to.as_ref().err().cloned());
            if let (Ok(from), Ok(to)) = (from, to) {
                if from == to {
                    list.push(
                        err(
                            Reference,
                            r.line,
                            format!(
                                "{}.{} cannot be measured against itself",
                                components[from.component].id, from.port
                            ),
                        )
                        .with_subcode(Subcode::SelfAnnotation)
                        .with_hint("name two distinct terminals"),
                    );
                }
            }
        }
        return Ok(None);
    }
    let (mut wires, nets) = match net::connect(&components, links, &ids) {
        Ok(v) => v,
        Err(e) => {
            fail(e, &mut errors)?;
            return Ok(None);
        }
    };
    let mut annotations =
        annotations::bind(&components, &ids, &wires, raws, |e| fail(e, &mut errors))?;
    if errors.as_deref().is_some_and(|l| !l.is_empty()) {
        return Ok(None);
    }
    let step = |res: Result<()>, errors: &mut Option<&mut Vec<Error>>| match res {
        Ok(()) => Ok(true),
        Err(e) => {
            fail(e, errors)?;
            Ok(false)
        }
    };
    if places.iter().any(|p| matches!(p, Place::Draft))
        && !step(
            draft::apply(&mut components, &places, &wires, limits.work),
            &mut errors,
        )?
    {
        return Ok(None);
    }
    if !step(
        layout::place(&mut components, &places, &ids, limits.placement_depth),
        &mut errors,
    )? || !step(fit::apply(&mut components, &wires), &mut errors)?
    {
        return Ok(None);
    }
    let sheet = match layout::route(&components, &mut wires, &mut annotations, options) {
        Ok(s) => s,
        Err(e) => {
            fail(e, &mut errors)?;
            return Ok(None);
        }
    };
    if errors.is_some() {
        return Ok(None);
    }
    let placements = places
        .into_iter()
        .enumerate()
        .filter(|(_, p)| !matches!(p, Place::At(_)))
        .collect();
    Ok(Some(Document {
        placements,
        components,
        wires,
        annotations,
        nets,
        sheet,
        options,
    }))
}

pub(super) fn document<'a>(
    source: &'a str,
    options: Options<'a>,
    lines: &[usize],
) -> Result<Document<'a>> {
    Ok(compile_core(source, options, lines, None)?.unwrap())
}

fn lookup_schema(kind: &str) -> Option<Schema> {
    if let Some(s) = schema(kind) {
        return Some(s);
    }
    if kind.len() > 32 || !kind.is_ascii() {
        return None;
    }
    let mut lower = [0u8; 32];
    for (dst, &src) in lower.iter_mut().zip(kind.as_bytes()) {
        *dst = src.to_ascii_lowercase();
    }
    std::str::from_utf8(&lower[..kind.len()])
        .ok()
        .and_then(schema)
}

pub(super) fn diagnose_document<'a>(
    source: &'a str,
    options: Options<'a>,
    lines: &[usize],
) -> Vec<Error> {
    let mut errors = Vec::new();
    let _ = compile_core(source, options, lines, Some(&mut errors));
    errors
}
