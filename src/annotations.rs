//! Directed voltage and current references: grammar, binding and placement.
use super::*;
use std::collections::HashMap;

/// Physical quantity and direction-specific setting of a directed reference.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Quantity {
    /// Potential of `from` relative to `to`, written `voltage … across A -> B`.
    Voltage(AnnotationStyle),
    /// Reference direction from `from` to `to`, written `current … along A -> B`.
    Current(AnnotationPosition),
}
impl Quantity {
    /// Canonical DSL keyword (`"voltage"` or `"current"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Voltage(_) => "voltage",
            Self::Current(_) => "current",
        }
    }
    pub(crate) fn signs(self) -> bool {
        self == Self::Voltage(AnnotationStyle::Signs)
    }
    pub(crate) fn parse(name: &str, style: Option<&str>, pos: Option<&str>) -> Result<Self> {
        Ok(match name {
            "voltage" => Self::Voltage(style.map_or(Ok(AnnotationStyle::Arrow), str::parse)?),
            _ => Self::Current(pos.map_or(Ok(AnnotationPosition::Mid), str::parse)?),
        })
    }
    /// Setting name and value, with `true` when the value is the default.
    pub(crate) fn setting(self) -> (&'static str, &'static str, bool) {
        match self {
            Self::Voltage(v) => ("style", v.as_str(), v == AnnotationStyle::Arrow),
            Self::Current(v) => ("pos", v.as_str(), v == AnnotationPosition::Mid),
        }
    }
}
/// Resolved position of a directed reference, in sheet units.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// Side that was chosen. Never [`AnnotationSide::Auto`].
    pub side: AnnotationSide,
    /// Tail of the arrow, or the centre of the plus sign.
    pub start: Point,
    /// Tip of the arrow, or the centre of the minus sign.
    pub end: Point,
    /// Baseline point of the label.
    pub label: Point,
    /// SVG `text-anchor` value of the label.
    pub anchor: &'static str,
    /// Extent of the whole reference.
    pub rect: Rect,
    // Painted areas in thousandths. A diagonal arrow leaves the corners of
    // `rect` empty.
    pub(crate) boxes: Vec<Rect>,
}
/// Directed voltage or current reference in a [`Document`].
///
/// A reference never changes the netlist.
#[derive(Debug)]
pub struct Annotation<'a> {
    /// Quantity with its style or position.
    pub quantity: Quantity,
    /// Display label (empty if none was supplied).
    pub label: &'a str,
    /// Positive terminal of a voltage, or the start of a current.
    pub from: Terminal<'a>,
    /// Negative terminal of a voltage, or the end of a current.
    pub to: Terminal<'a>,
    /// Color token, alias, or CSS color.
    pub color: &'a str,
    /// Side requested in the source.
    pub side: AnnotationSide,
    /// One-based source line where this reference was declared.
    pub line: usize,
    /// Index into [`Document::wires`] when a current follows a wire between two components.
    pub wire: Option<usize>,
    /// Resolved position on the sheet.
    pub mark: Mark,
}
/// Canonical declaration shared by the formatter, the AST and SVG recovery.
pub(crate) fn declaration(
    quantity: Quantity,
    label: &str,
    side: AnnotationSide,
    [from, to]: [&dyn fmt::Display; 2],
    color: &str,
) -> String {
    let mut opts = Vec::new();
    if side != AnnotationSide::Auto {
        opts.push(format!("side={side}"))
    }
    let (key, value, default) = quantity.setting();
    if !default {
        opts.push(format!("{key}={value}"))
    }
    let quoted = if label.is_empty() {
        String::new()
    } else {
        format!(" \"{label}\"")
    };
    let prep = preposition(quantity.as_str());
    let color = if color == "#slate" {
        String::new()
    } else {
        format!(" {color}")
    };
    format!(
        "{}{quoted} {prep} {from} -> {to}{color}{}",
        quantity.as_str(),
        format::bracket(&opts)
    )
}
fn preposition(quantity: &str) -> &'static str {
    if quantity == "voltage" {
        "across"
    } else {
        "along"
    }
}
/// A reference split at its endpoints. `lead` ends with the preposition.
pub(super) struct Syntax<'a> {
    pub lead: &'a str,
    quantity: &'a str,
    label: Option<&'a str>,
    prep: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    pub tail: &'a str,
}
impl Syntax<'_> {
    pub fn current(&self) -> bool {
        self.quantity == "current"
    }
}
pub(super) fn leads(s: &str) -> bool {
    ["voltage", "current"].iter().any(|k| {
        s.strip_prefix(k)
            .is_some_and(|t| t.starts_with(char::is_whitespace))
    })
}
/// Scan a trimmed line for which [`leads`] holds.
pub(super) fn scan(s: &str, line: usize) -> Result<Syntax<'_>> {
    let bad = |text: &'static str| err(Syntax, line, text).with_subcode(Subcode::InvalidSource);
    let mut rest = s;
    let quantity = parse::word(&mut rest);
    let label = if rest.starts_with('"') {
        Some(parse::quoted(&mut rest, line)?)
    } else {
        None
    };
    let prep = parse::word(&mut rest);
    if !matches!(prep, "across" | "along") {
        return Err(bad("expected across or along"));
    }
    let lead = &s[..prep.as_ptr() as usize - s.as_ptr() as usize + prep.len()];
    let (from, to) = rest.split_once("->").ok_or_else(|| bad("expected ->"))?;
    let mut tail = to.trim_start();
    let to = parse::word(&mut tail);
    Ok(Syntax {
        lead,
        quantity,
        label,
        prep,
        from: from.trim(),
        to,
        tail,
    })
}
/// Parsed declaration whose endpoints are not resolved yet.
pub(super) struct Raw<'a> {
    quantity: Quantity,
    label: &'a str,
    pub from: (&'a str, &'a str),
    pub to: (&'a str, &'a str),
    color: &'a str,
    side: AnnotationSide,
    pub line: usize,
}
pub(super) fn parse<'a>(raw: &'a str, line: usize) -> Result<Raw<'a>> {
    let s = scan(raw.trim(), line)?;
    let wanted = preposition(s.quantity);
    if s.prep != wanted {
        let (a, b) = diagnostics::slice_span(raw, s.prep);
        return Err(err(
            Syntax,
            line,
            format!("{} references use {wanted}, not {}", s.quantity, s.prep),
        )
        .with_subcode(Subcode::InvalidSource)
        .with_span(a, b)
        .with_hint(format!("write '{} … {wanted} A.p -> B.q'", s.quantity)));
    }
    let from = parse::endpoint(s.from, line)?;
    let to = parse::endpoint(s.to, line)?;
    if s.label
        .is_some_and(|l| !(1..=256).contains(&l.encode_utf16().count()))
    {
        return Err(err(
            Code::Option,
            line,
            "a reference label needs 1 through 256 characters",
        )
        .with_subcode(Subcode::MalformedOption));
    }
    let (color, attrs) = parse::tail(s.tail, line, false, true)?;
    let voltage = s.quantity == "voltage";
    let setting = if voltage { "style" } else { "pos" };
    if let Some((key, _)) = attrs.iter().find(|(k, _)| *k != "side" && *k != setting) {
        return Err(err(
            Code::Option,
            line,
            format!("unknown {} option '{key}'", s.quantity),
        )
        .with_subcode(Subcode::MalformedOption)
        .with_hint(format!("valid options: side, {setting}")));
    }
    let at = |mut e: Error, values: &[&str]| {
        e.line = line;
        e.with_hint(format!("valid values: {}", values.join(", ")))
    };
    let values = if voltage {
        ["arrow", "signs"].as_slice()
    } else {
        &["before", "mid", "after"]
    };
    Ok(Raw {
        quantity: Quantity::parse(s.quantity, get(&attrs, "style"), get(&attrs, "pos"))
            .map_err(|e| at(e, values))?,
        label: s.label.unwrap_or(""),
        from,
        to,
        color,
        side: get(&attrs, "side")
            .map_or(Ok(AnnotationSide::Auto), str::parse)
            .map_err(|e| at(e, &["auto", "top", "bottom", "left", "right"]))?,
        line,
    })
}

/// Resolve endpoints and branches. `fail` decides whether an error ends the pass.
pub(super) fn bind<'a>(
    parts: &[Component<'a>],
    ids: &HashMap<&str, usize>,
    wires: &[Wire<'a>],
    raws: Vec<Raw<'a>>,
    mut fail: impl FnMut(Error) -> Result<()>,
) -> Result<Vec<Annotation<'a>>> {
    let pair = |a: Terminal<'a>, b: Terminal<'a>| (a.min(b), a.max(b));
    let mut branches = HashMap::<_, (usize, usize)>::new();
    if raws
        .iter()
        .any(|r| matches!(r.quantity, Quantity::Current(_)) && r.from.0 != r.to.0)
    {
        for (i, w) in wires.iter().enumerate() {
            branches.entry(pair(w.from, w.to)).or_insert((i, 0)).1 += 1
        }
    }
    let mut seen = HashMap::new();
    let mut resolve = |r: Raw<'a>| -> Result<Annotation<'a>> {
        let line = r.line;
        let from = net::resolve(parts, ids, r.from, line)?;
        let to = net::resolve(parts, ids, r.to, line)?;
        let name = |t: Terminal<'_>| format!("{}.{}", parts[t.component].id, t.port);
        if from == to {
            return Err(err(
                Reference,
                line,
                format!("{} cannot be measured against itself", name(from)),
            )
            .with_subcode(Subcode::SelfAnnotation)
            .with_hint("name two distinct terminals"));
        }
        let key = pair(from, to);
        let mut wire = None;
        let mut slot = 0;
        if let Quantity::Current(pos) = r.quantity {
            if from.component != to.component {
                let (i, n) = branches.get(&key).copied().unwrap_or_default();
                let route = format!("{} -> {}", name(from), name(to));
                if n == 0 {
                    return Err(err(
                        Reference,
                        line,
                        format!("current along {route} needs a wire between those terminals"),
                    )
                    .with_subcode(Subcode::MissingCurrentBranch)
                    .with_hint("connect both terminals, or name two terminals of one component"));
                }
                if n > 1 {
                    return Err(err(
                        Topology,
                        line,
                        format!(
                            "current along {route} is ambiguous: {n} wires join those terminals"
                        ),
                    )
                    .with_subcode(Subcode::AmbiguousCurrentBranch)
                    .with_hint("keep one wire between both terminals"));
                }
                wire = Some(i)
            }
            // Before one end of a branch is after the other end.
            if pos != AnnotationPosition::Mid {
                slot = 1 + u8::from((pos == AnnotationPosition::Before) == (from < to))
            }
        }
        if let Some(first) = seen.insert((r.quantity.as_str(), key, r.side, slot), line) {
            return Err(err(
                Topology,
                line,
                format!(
                    "this {} reference repeats line {first}",
                    r.quantity.as_str()
                ),
            )
            .with_subcode(Subcode::CompetingAnnotation)
            .with_hint("choose another side or position, or remove one of the two"));
        }
        Ok(Annotation {
            quantity: r.quantity,
            label: r.label,
            from,
            to,
            color: r.color,
            side: r.side,
            line,
            wire,
            mark: Mark {
                side: r.side,
                start: Point::default(),
                end: Point::default(),
                label: Point::default(),
                anchor: "middle",
                rect: Rect::EMPTY,
                boxes: Vec::new(),
            },
        })
    };
    let mut out = Vec::with_capacity(raws.len());
    for r in raws {
        match resolve(r) {
            Ok(a) => out.push(a),
            Err(e) => fail(e)?,
        }
    }
    Ok(out)
}

// Placement works in thousandths, like @schemd/core, so that every rounding
// step gives the same coordinates.
fn mil(v: f64) -> f64 {
    (v * 1000.).round()
}
/// `Math.round`: halves go towards positive infinity.
fn near(v: f64) -> f64 {
    let f = v.floor();
    if v - f >= 0.5 { f + 1. } else { f }
}
fn mil_point(p: Point) -> Point {
    Point {
        x: mil(p.x),
        y: mil(p.y),
    }
}
pub(crate) fn mil_rect(r: Rect) -> Rect {
    Rect {
        l: mil(r.l),
        t: mil(r.t),
        r: mil(r.r),
        b: mil(r.b),
    }
}
fn units(v: f64) -> f64 {
    v / 1000. + 0.
}
pub(crate) fn span(a: Point, b: Point) -> Rect {
    Rect {
        l: a.x.min(b.x),
        t: a.y.min(b.y),
        r: a.x.max(b.x),
        b: a.y.max(b.y),
    }
}
/// Whether the open rectangle contains a part of the segment.
pub(crate) fn enters(a: Point, b: Point, r: Rect) -> bool {
    if a.x == b.x || a.y == b.y {
        return span(a, b).hit(r);
    }
    let cut = |p: f64, q: f64, lo: f64, hi: f64| {
        let (u, v) = ((lo - p) / (q - p), (hi - p) / (q - p));
        (u.min(v), u.max(v))
    };
    let (x0, x1) = cut(a.x, b.x, r.l, r.r);
    let (y0, y1) = cut(a.y, b.y, r.t, r.b);
    x0.max(y0).max(0.) < x1.min(y1).min(1.)
}
pub(crate) fn wire_label(w: &Wire<'_>) -> Option<Rect> {
    let half = mil(text_width(w.label()?, 11., false) / 2. + 3.);
    let Point { x, y } = mil_point(w.label_point());
    Some(Rect {
        l: x - half,
        t: y - 20_000.,
        r: x + half,
        b: y,
    })
}
/// Points on the drawn wire. A curve gives 24 chords.
pub(crate) fn trace(w: &Wire<'_>) -> Vec<Point> {
    let pts: Vec<_> = w.points.iter().map(|&p| mil_point(p)).collect();
    let (Curve::Bezier, &[a, b, c, d]) = (w.curve, pts.as_slice()) else {
        return pts;
    };
    (0..=24)
        .map(|step| {
            let t = step as f64 / 24.;
            let s = 1. - t;
            let mix = |a: f64, b: f64, c: f64, d: f64| {
                near(s * s * s * a + 3. * s * s * t * b + 3. * s * t * t * c + t * t * t * d)
            };
            Point {
                x: mix(a.x, b.x, c.x, d.x),
                y: mix(a.y, b.y, c.y, d.y),
            }
        })
        .collect()
}
/// Point and direction at a fraction of the length of a trace.
fn along(pts: &[Point], frac: f64, curved: bool) -> (Point, f64, f64) {
    let size = |p: &[Point]| {
        let (dx, dy) = (p[1].x - p[0].x, p[1].y - p[0].y);
        if curved {
            dx.hypot(dy)
        } else {
            dx.abs() + dy.abs()
        }
    };
    let mut rem = pts.windows(2).map(size).sum::<f64>() * frac;
    let mut chords = pts.windows(2).peekable();
    while let Some(p) = chords.next() {
        let len = size(p);
        if len > 0. && rem <= len || chords.peek().is_none() {
            let (dx, dy) = (p[1].x - p[0].x, p[1].y - p[0].y);
            let mag = dx.hypot(dy);
            let step = |d: f64| (d * rem / if len == 0. { 1. } else { len }).round();
            return (p[0].offset(step(dx), step(dy)), dx / mag, dy / mag);
        }
        rem -= len
    }
    (Point::default(), f64::NAN, f64::NAN)
}
const CONTAINERS: [&str; 9] = [
    "package",
    "component",
    "node",
    "device",
    "system",
    "partition",
    "fragment",
    "interaction",
    "region",
];
pub(crate) fn container(c: &Component<'_>) -> bool {
    CONTAINERS.contains(&c.kind)
}
const SIDES: [AnnotationSide; 4] = [
    AnnotationSide::Top,
    AnnotationSide::Bottom,
    AnnotationSide::Right,
    AnnotationSide::Left,
];
/// What a reference measures. The stroke runs `half` each way from `at` along
/// (`ux`, `uy`), then moves `reach` to one side.
struct Target {
    at: Point,
    ux: f64,
    uy: f64,
    half: f64,
    reach: [f64; 4],
    slack: f64,
    label: f64,
}
impl Target {
    fn new(a: &Annotation<'_>, parts: &[Component<'_>], wires: &[Wire<'_>]) -> Self {
        let part = &parts[a.from.component];
        let label = if a.label.is_empty() {
            0.
        } else {
            mil(text_width(a.label, 11., false))
        };
        let frac = match a.quantity {
            Quantity::Current(AnnotationPosition::Before) => 0.25,
            Quantity::Current(AnnotationPosition::After) => 0.75,
            _ => 0.5,
        };
        if let Some(i) = a.wire {
            let w = &wires[i];
            let forward = w.from.component == a.from.component;
            let frac = if forward { frac } else { 1. - frac };
            let (at, ux, uy) = along(&trace(w), frac, w.curve == Curve::Bezier);
            return Self {
                at,
                ux,
                uy,
                half: if forward { 12_000. } else { -12_000. },
                reach: [12_000.; 4],
                slack: -1.,
                label,
            };
        }
        let end = |t: Terminal<'_>| {
            mil_point(
                parts[t.component]
                    .port(t.port)
                    .map_or(Point::default(), |p| p.point),
            )
        };
        let (from, to) = (end(a.from), end(a.to));
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let len = dx.hypot(dy);
        let mut reach = [18_000.; 4];
        let mut slack = -1.;
        if a.from.component == a.to.component {
            let mut r = mil_rect(part.body());
            for l in part.label_rects() {
                r.grow(l)
            }
            let Point { x, y } = mil_point(part.center);
            reach = [y - r.t, r.b - y, r.r - x, x - r.l].map(|v| v + 10_000.);
            // Prefer below, where the value line reaches barely further than
            // the designator above.
            slack = 2_000.
        }
        Self {
            at: from.offset(dx * frac, dy * frac),
            ux: dx / len,
            uy: dy / len,
            half: match a.quantity {
                Quantity::Current(_) => (len * 0.22).clamp(6_000., 12_000.),
                Quantity::Voltage(style) => {
                    let half = len / 2. - (len * 0.15).min(8_000.);
                    // A voltage arrow points at its positive end.
                    if style == AnnotationStyle::Arrow {
                        -half
                    } else {
                        half
                    }
                }
            },
            reach,
            slack,
            label,
        }
    }
    fn place(&self, a: &Annotation<'_>, step: usize) -> Result<Mark> {
        let bad = |text: Cow<'static, str>| err(Geometry, a.line, text);
        let (ux, uy, half) = (self.ux, self.uy, self.half);
        if !ux.is_finite() {
            return Err(bad("the terminals of this reference coincide".into())
                .with_hint("move the components apart"));
        }
        let signs = a.quantity.signs();
        let k = SIDES.iter().position(|&s| s == a.side).unwrap_or_else(|| {
            let first = if ux.abs() >= uy.abs() { 0 } else { 2 };
            let slack = if first == 0 { self.slack } else { -1. };
            let second = self.reach[first + 1] <= self.reach[first] + slack;
            first + usize::from(second != (step % 2 == 1))
        });
        let (nx, ny) = [(0., -1.), (0., 1.), (1., 0.), (-1., 0.)][k];
        let beside = nx != 0.;
        if (if beside { uy } else { ux }).abs() < 0.5 {
            return Err(
                bad(format!("side={} runs along this reference", SIDES[k]).into()).with_hint(
                    if beside {
                        "use side=top or side=bottom"
                    } else {
                        "use side=left or side=right"
                    },
                ),
            );
        }
        let away = self.reach[k] + (step / 2) as f64 * 15_000.;
        let mid = self.at.offset(nx * away, ny * away);
        let end = |s: f64| Point {
            x: near(mid.x + s * ux * half),
            y: near(mid.y + s * uy * half),
        };
        let (p, q) = (end(-1.), end(1.));
        let (sx, sy) = ((q.x - p.x).abs(), (q.y - p.y).abs());
        let mut boxes = Vec::new();
        let mut stroke = |s: f64, e: f64| {
            let point = |t: f64| p.offset((q.x - p.x) * t, (q.y - p.y) * t);
            let r = span(point(s), point(e));
            boxes.push(Rect {
                l: r.l - 5_000.,
                t: r.t - 5_000.,
                r: r.r + 5_000.,
                b: r.b + 5_000.,
            })
        };
        if signs {
            stroke(0., 0.);
            stroke(1., 1.)
        } else {
            let n = if sx != 0. && sy != 0. {
                (half.abs() / 5_000.).ceil().min(64.)
            } else {
                1.
            };
            for i in 0..n as usize {
                stroke(i as f64 / n, (i + 1) as f64 / n)
            }
        }
        let point = |x: f64, y: f64| Point {
            x: near(mid.x + nx * x),
            y: near(mid.y + if beside { 4_000. } else { y }),
        };
        let mut label = point(-4_000., 4_000.);
        if !a.label.is_empty() {
            let w = self.label;
            let area = |at: Point| {
                let left = at.x
                    - if !beside {
                        w / 2.
                    } else if nx < 0. {
                        w
                    } else {
                        0.
                    };
                Rect {
                    l: left - 3_000.,
                    t: at.y - 11_000.,
                    r: left + w + 3_000.,
                    b: at.y + 4_000.,
                }
            };
            // Signs keep the label between them while it fits. Everything else
            // sits outside the stroke, clear of its slope.
            if !signs || boxes.iter().any(|b| b.hit(area(label))) {
                let lean = if beside {
                    8_000. * sx / sy
                } else {
                    (w + 6_000.).min(sx) / 2. * (sy / sx) + if signs { 2_000. } else { 0. }
                };
                label = point(
                    8_000. + lean,
                    if ny < 0. {
                        -7_000. - lean
                    } else {
                        15_000. + lean
                    },
                )
            }
            boxes.push(area(label))
        }
        let mut rect = boxes[0];
        for &b in &boxes[1..] {
            rect.grow(b)
        }
        let unit = |p: Point| Point {
            x: units(p.x),
            y: units(p.y),
        };
        Ok(Mark {
            side: SIDES[k],
            start: unit(p),
            end: unit(q),
            label: unit(label),
            anchor: match k {
                2 => "start",
                3 => "end",
                _ => "middle",
            },
            rect,
            boxes,
        })
    }
}
/// Nearest band first, trying the opposite side before moving out.
const STEPS: usize = 14;
struct Candidate {
    mark: Mark,
    hits: usize,
    // A part or a wire lies under this candidate.
    solid: bool,
}
impl Component<'_> {
    /// Text areas of the designator and value, in thousandths.
    pub(crate) fn label_rects(&self) -> impl Iterator<Item = Rect> {
        self.text().into_iter().filter_map(|l| {
            if l.text.is_empty() {
                return None;
            }
            let w = text_width(l.text, 12., false);
            let left = self.center.x + l.x
                - match l.anchor {
                    "start" => 0.,
                    "end" => w,
                    _ => w / 2.,
                };
            Some(mil_rect(Rect {
                l: left - 4.,
                t: self.center.y + l.y - 12.,
                r: left + w + 4.,
                b: self.center.y + l.y + 5.,
            }))
        })
    }
}
/// Give every reference a position. Explicit sides are reserved first.
pub(super) fn place(
    marks: &mut [Annotation<'_>],
    parts: &[Component<'_>],
    wires: &[Wire<'_>],
    o: Options<'_>,
) -> Result<()> {
    // Most comparisons fail on the first coordinate, so eight cost one unit.
    let work = std::cell::Cell::new(o.limits.work);
    let charge = |n: usize, line: usize| {
        work.set(
            work.get()
                .checked_sub(n.div_ceil(8))
                .ok_or_else(|| err(Limit, line, "reference placement limit"))?,
        );
        Ok::<_, Error>(())
    };
    // The first position that fails is reported, in the order of placement.
    let mut options: Vec<Vec<Result<Candidate>>> = marks
        .iter()
        .map(|a| {
            let target = Target::new(a, parts, wires);
            let stride = if a.side == AnnotationSide::Auto { 1 } else { 2 };
            (0..STEPS)
                .step_by(stride)
                .map(|step| {
                    target.place(a, step).map(|mark| Candidate {
                        mark,
                        hits: 0,
                        solid: false,
                    })
                })
                .collect()
        })
        .collect();
    // Drawings are larger than their list of references. Sort the references
    // and pass each obstacle over them once.
    let mut reach: Vec<_> = options
        .iter()
        .enumerate()
        .filter_map(|(i, list)| {
            list.iter()
                .flatten()
                .map(|c| c.mark.rect)
                .reduce(|mut a, b| {
                    a.grow(b);
                    a
                })
                .map(|r| (r, i))
        })
        .collect();
    reach.sort_unstable_by(|a, b| a.0.l.total_cmp(&b.0.l));
    let mut block = |r: Rect, segment: Option<(Point, Point)>, solid: bool, line: usize| {
        charge(reach.len(), line)?;
        for &(area, i) in &reach {
            if area.l >= r.r {
                break;
            }
            if !area.hit(r) {
                continue;
            }
            for c in options[i].iter_mut().flatten() {
                if !c.mark.rect.hit(r) {
                    continue;
                }
                charge(c.mark.boxes.len(), line)?;
                let hits = c
                    .mark
                    .boxes
                    .iter()
                    .filter(|&&b| match segment {
                        Some((p, q)) => enters(p, q, b),
                        None => b.hit(r),
                    })
                    .count();
                c.hits += hits;
                c.solid |= solid && hits > 0
            }
        }
        Ok(())
    };
    for c in parts {
        if !container(c) {
            block(mil_rect(c.body()), None, true, c.line)?
        }
        for r in c.label_rects() {
            block(r, None, false, c.line)?
        }
    }
    for w in wires {
        if let Some(area) = wire_label(w) {
            block(area, None, false, w.line)?
        }
        for p in trace(w).windows(2) {
            block(span(p[0], p[1]), Some((p[0], p[1])), true, w.line)?
        }
    }
    let sheet = o.bounds.map(|(w, h)| Rect {
        l: 0.,
        t: 0.,
        r: w as f64 * 1000.,
        b: h as f64 * 1000.,
    });
    let mut taken: Vec<usize> = Vec::with_capacity(marks.len());
    for auto in [false, true] {
        for i in 0..marks.len() {
            if (marks[i].side == AnnotationSide::Auto) != auto {
                continue;
            }
            let line = marks[i].line;
            // Beyond another part or wire, a reference would read as belonging
            // to it. Only a voltage between two parts may step over one.
            let near_only = matches!(marks[i].quantity, Quantity::Current(_))
                || marks[i].from.component == marks[i].to.component;
            let mut best: Option<(usize, Mark)> = None;
            let mut clash = None;
            let mut outside = false;
            let mut passed = [0, 0];
            for (step, option) in std::mem::take(&mut options[i]).into_iter().enumerate() {
                let c = option?;
                let passed = &mut passed[if auto { step % 2 } else { 0 }];
                let limit = best.as_ref().map_or(usize::MAX, |b| b.0);
                if *passed >= limit {
                    continue;
                }
                if sheet.is_some_and(|s| {
                    let r = c.mark.rect;
                    r.l < s.l || r.t < s.t || r.r > s.r || r.b > s.b
                }) {
                    outside = true;
                    continue;
                }
                let cost = *passed + c.hits;
                if near_only && c.solid {
                    *passed = 1_000
                }
                let mut free = true;
                charge(taken.len(), line)?;
                for &j in &taken {
                    let other = &marks[j].mark;
                    if !other.rect.hit(c.mark.rect) {
                        continue;
                    }
                    charge(other.boxes.len() * c.mark.boxes.len(), line)?;
                    if other
                        .boxes
                        .iter()
                        .any(|&a| c.mark.boxes.iter().any(|&b| a.hit(b)))
                    {
                        free = false;
                        clash = Some(marks[j].line)
                    }
                }
                if free && cost < limit {
                    best = Some((cost, c.mark))
                }
            }
            let Some((_, mark)) = best else {
                return Err(match clash.filter(|_| !outside) {
                    Some(other) => err(
                        Geometry,
                        line,
                        format!("this reference overlaps the one on line {other}"),
                    )
                    .with_hint("choose another side or position"),
                    None => err(Geometry, line, "this reference is outside the sheet")
                        .with_hint("use bounds=\"auto\" or another side"),
                });
            };
            marks[i].mark = mark;
            taken.push(i)
        }
    }
    for a in marks {
        let r = &mut a.mark.rect;
        *r = Rect {
            l: units(r.l),
            t: units(r.t),
            r: units(r.r),
            b: units(r.b),
        }
    }
    Ok(())
}
