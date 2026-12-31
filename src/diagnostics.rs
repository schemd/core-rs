//! Diagnostics, subcodes, typo hints, and overlap auditing.

use super::*;

macro_rules! subcodes {
    ($($v:ident => $s:literal,)+) => {
        /// Stable diagnostic sub-codes matching `@schemd/core/diagnostics`.
        #[non_exhaustive]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Subcode {
            $(#[doc = concat!("Diagnostic subcode `", $s, "`.")] $v,)+
        }
        impl Subcode {
            /// Kebab-case identifier matching `@schemd/core/diagnostics`.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$v => $s,)+ }
            }
        }
    };
}

subcodes! {
    Overlap => "overlap",
    WireAgainstBody => "wire-against-body",
    WireAgainstFreePin => "wire-against-free-pin",
    WireNoRoute => "wire-no-route",
    WireTooClose => "wire-too-close",
    WireRouteIntersects => "wire-route-intersects",
    WireMarkerIntersects => "wire-marker-intersects",
    WireBridgeCrowded => "wire-bridge-crowded",
    WireCrossingLimit => "wire-crossing-limit",
    WireComplexityLimit => "wire-complexity-limit",
    WireOutOfBounds => "wire-out-of-bounds",
    ComponentOutOfBounds => "component-out-of-bounds",
    SheetTooLarge => "sheet-too-large",
    UnknownKind => "unknown-kind",
    UnknownComponent => "unknown-component",
    InvalidPort => "invalid-port",
    SelfConnection => "self-connection",
    SelfAnnotation => "self-annotation",
    MissingCurrentBranch => "missing-current-branch",
    AmbiguousCurrentBranch => "ambiguous-current-branch",
    CompetingAnnotation => "competing-annotation",
    AnnotationLimit => "annotation-limit",
    DuplicateId => "duplicate-id",
    DuplicateOption => "duplicate-option",
    MalformedOption => "malformed-option",
    InvalidColor => "invalid-color",
    MissingColor => "missing-color",
    BusWidthRequired => "bus-width-required",
    BusWidthMismatch => "bus-width-mismatch",
    PlacementCycle => "placement-cycle",
    PlacementDepthLimit => "placement-depth-limit",
    PlacementUnknownRef => "placement-unknown-ref",
    PlacementInvalidPort => "placement-invalid-port",
    PlacementSelfRef => "placement-self-ref",
    PlacementNegativeGap => "placement-negative-gap",
    SubcircuitError => "subcircuit-error",
    EmptyDocument => "empty-document",
    InvalidSource => "invalid-source",
    InvalidOptions => "invalid-options",
    SvgByteLimit => "svg-byte-limit",
    Other => "other",
}

impl fmt::Display for Subcode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Code {
    /// Lowercase category name matching the `@schemd/core` semantic contract.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::Option => "option",
            Self::Limit => "limit",
            Self::Reference => "reference",
            Self::Topology => "topology",
            Self::Placement => "placement",
            Self::Geometry => "geometry",
            Self::Routing => "routing",
            Self::Unsupported => "unsupported",
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Error {
    /// Construct a new diagnostic error.
    #[must_use]
    pub fn new(code: Code, line: usize, message: impl Into<Cow<'static, str>>) -> Self {
        Self {
            code,
            subcode: Subcode::Other,
            line,
            column: None,
            end_column: None,
            message: message.into(),
            hint: None,
        }
    }

    /// Attach a fine-grained diagnostic sub-code.
    #[must_use]
    pub fn with_subcode(mut self, subcode: Subcode) -> Self {
        self.subcode = subcode;
        self
    }

    /// Attach a 1-based column span (`column..end_column`).
    #[must_use]
    pub fn with_span(mut self, column: usize, end_column: usize) -> Self {
        self.column = Some(column);
        self.end_column = Some(end_column.max(column + 1));
        self
    }

    /// Attach an actionable repair hint.
    #[must_use]
    pub fn with_hint(mut self, hint: impl Into<Cow<'static, str>>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Render a human-friendly diagnostic report with source snippet, gutter,
    /// caret underline, and optional repair hint.
    #[must_use]
    pub fn render_report(&self, source: &str) -> String {
        let mut out = String::with_capacity(160);
        w!(
            &mut out,
            "error[{}/{}]: {}\n",
            self.code,
            self.subcode,
            self.message
        );
        if self.line > 0 {
            let col = self.column.unwrap_or(1);
            w!(&mut out, " --> line {}:{col}\n", self.line);
            if let Some(text) = source.lines().nth(self.line - 1) {
                let ln = self.line.to_string();
                let pad = ln.len();
                let start = col.saturating_sub(1);
                let len = match (self.column, self.end_column) {
                    (Some(c), Some(e)) if e > c => e - c,
                    _ => text.trim_end().chars().count().saturating_sub(start).max(1),
                };
                w!(
                    &mut out,
                    "{:>pad$} |\n{ln} | {text}\n{:>pad$} | {:start$}{:^<len$}\n",
                    "",
                    "",
                    "",
                    ""
                );
            }
        }
        if let Some(hint) = &self.hint {
            w!(&mut out, " = hint: {hint}\n");
        }
        out
    }
}

/// Render multiple diagnostics against `source` into a single human-readable report.
#[must_use]
pub fn render_diagnostics(source: &str, errors: &[Error]) -> String {
    errors
        .iter()
        .map(|e| e.render_report(source))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn closest_match<'a>(
    needle: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let a = needle.as_bytes();
    if a.is_empty() || a.len() > 48 {
        return None;
    }
    let (mut best, max_d) = (None, if a.len() <= 3 { 1 } else { 2 });
    for cand in candidates {
        let b = cand.as_bytes();
        if b.len() > 48 || a.len().abs_diff(b.len()) > max_d {
            continue;
        }
        let d = edit_distance(a, b, max_d);
        if d <= max_d && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((cand, d));
        }
    }
    best.map(|(s, _)| s)
}

fn edit_distance(a: &[u8], b: &[u8], limit: usize) -> usize {
    let (mut prev, mut curr) = ([0u8; 49], [0u8; 49]);
    for (j, slot) in prev.iter_mut().enumerate().take(b.len() + 1) {
        *slot = j as u8;
    }
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = (i + 1) as u8;
        let mut row_min = curr[0] as usize;
        for (j, &cb) in b.iter().enumerate() {
            let v = (prev[j + 1] + 1)
                .min(curr[j] + 1)
                .min(prev[j] + u8::from(!ca.eq_ignore_ascii_case(&cb)));
            curr[j + 1] = v;
            row_min = row_min.min(v as usize);
        }
        if row_min > limit {
            return limit + 1;
        }
        prev[..=b.len()].copy_from_slice(&curr[..=b.len()]);
    }
    prev[b.len()] as usize
}

pub(crate) fn slice_span(raw_line: &str, token: &str) -> (usize, usize) {
    let (base, ptr) = (raw_line.as_ptr() as usize, token.as_ptr() as usize);
    let off = if ptr >= base && ptr <= base + raw_line.len() {
        ptr - base
    } else {
        raw_line.len() - raw_line.trim_start().len()
    };
    let col = raw_line[..off].chars().count() + 1;
    (col, col + token.chars().count().max(1))
}

/// A detected overlap between a component label and another element on the sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelOverlap {
    /// Component index in `Document::components()` whose label overlaps.
    pub component: usize,
    /// Which label text overlapped (`"id"` or `"value"`).
    pub label_role: &'static str,
    /// Kind of target overlapped (`"body"`, `"label"`, or `"wire"`).
    pub target_kind: &'static str,
    /// Index of the target component or wire.
    pub target_index: usize,
    /// A clear `label-pos` side if one avoids all overlaps.
    pub suggested_label_pos: Option<&'static str>,
}

/// A directed reference drawn over another element of the sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnotationOverlap {
    /// Index into [`Document::annotations`].
    pub annotation: usize,
    /// Kind of target (`"body"`, `"label"`, or `"wire"`).
    pub target_kind: &'static str,
    /// Index of the target component or wire.
    pub target_index: usize,
}

fn label_boxes(c: &Component<'_>, pos_override: Option<&str>) -> [Option<(&'static str, Rect)>; 2] {
    if c.family == Family::Uml {
        return [None, None];
    }
    let labels = c.text_with_pos(pos_override);
    let mut out = [None, None];
    for (idx, role) in [(0, "id"), (1, "value")] {
        let l = &labels[idx];
        if l.text.is_empty() {
            continue;
        }
        let w = text_width(l.text, 12., false);
        let x = l.x
            + match l.anchor {
                "start" => w / 2.,
                "end" => -w / 2.,
                _ => 0.,
            };
        out[idx] = Some((
            role,
            Rect {
                l: c.center.x + x - (w / 2. + 2.),
                r: c.center.x + x + (w / 2. + 2.),
                t: c.center.y + l.y - 10.,
                b: c.center.y + l.y + 3.,
            },
        ));
    }
    out
}

fn segment_hits_rect(a: Point, b: Point, r: Rect) -> bool {
    if a.x.max(b.x) <= r.l || a.x.min(b.x) >= r.r || a.y.max(b.y) <= r.t || a.y.min(b.y) >= r.b {
        return false;
    }
    if (a.x - b.x).abs() < 1e-9 || (a.y - b.y).abs() < 1e-9 {
        return true;
    }
    // Check midpoint and endpoints for diagonal/curved segments.
    let mid = Point {
        x: (a.x + b.x) * 0.5,
        y: (a.y + b.y) * 0.5,
    };
    let inside = |p: Point| p.x > r.l && p.x < r.r && p.y > r.t && p.y < r.b;
    inside(a) || inside(b) || inside(mid)
}

impl Document<'_> {
    /// Detect pure-geometry overlaps between component labels and other bodies,
    /// labels, or routed wires, suggesting a clear `label-pos` when available.
    #[must_use]
    pub fn check_label_overlaps(&self) -> Vec<LabelOverlap> {
        let bodies: Vec<Rect> = self.components.iter().map(Component::body).collect();
        let all_labels: Vec<[Option<(&'static str, Rect)>; 2]> = self
            .components
            .iter()
            .map(|c| label_boxes(c, None))
            .collect();

        let hits_anything = |ci: usize, rect: Rect| -> Option<(&'static str, usize)> {
            for (j, &body) in bodies.iter().enumerate() {
                if j != ci && rect.hit(body) {
                    return Some(("body", j));
                }
            }
            for (j, boxes) in all_labels.iter().enumerate() {
                if j == ci {
                    continue;
                }
                for b in boxes.iter().flatten() {
                    if rect.hit(b.1) {
                        return Some(("label", j));
                    }
                }
            }
            for (wi, w) in self.wires.iter().enumerate() {
                for seg in w.points.windows(2) {
                    if segment_hits_rect(seg[0], seg[1], rect) {
                        return Some(("wire", wi));
                    }
                }
            }
            None
        };

        let mut overlaps = Vec::new();
        for (ci, boxes) in all_labels.iter().enumerate() {
            for &(role, rect) in boxes.iter().flatten() {
                if let Some((target_kind, target_index)) = hits_anything(ci, rect) {
                    let suggested = ["top", "bottom", "left", "right"].into_iter().find(|&pos| {
                        let cand = label_boxes(&self.components[ci], Some(pos));
                        cand.iter()
                            .flatten()
                            .all(|&(_, r)| hits_anything(ci, r).is_none())
                    });
                    overlaps.push(LabelOverlap {
                        component: ci,
                        label_role: role,
                        target_kind,
                        target_index,
                        suggested_label_pos: suggested,
                    });
                }
            }
        }
        overlaps
    }

    /// List each part, label and wire that lies under a directed reference.
    ///
    /// References never overlap each other in a compiled document.
    #[must_use]
    pub fn check_annotation_overlaps(&self) -> Vec<AnnotationOverlap> {
        let mut out = Vec::new();
        for (annotation, a) in self.annotations.iter().enumerate() {
            let mut add = |target_kind, target_index, hit: &dyn Fn(Rect) -> bool| {
                if a.mark.boxes.iter().any(|&b| hit(b)) {
                    out.push(AnnotationOverlap {
                        annotation,
                        target_kind,
                        target_index,
                    })
                }
            };
            for (i, c) in self.components.iter().enumerate() {
                let body = annotations::mil_rect(c.body());
                if !annotations::container(c) {
                    add("body", i, &|b| b.hit(body))
                }
                add("label", i, &|b| c.label_rects().any(|l| b.hit(l)))
            }
            for (i, w) in self.wires.iter().enumerate() {
                let label = annotations::wire_label(w);
                let trace = annotations::trace(w);
                add("wire", i, &|b| {
                    label.is_some_and(|l| b.hit(l))
                        || trace.windows(2).any(|p| annotations::enters(p[0], p[1], b))
                })
            }
        }
        out
    }
}

/// Diagnose a flat diagram without stopping at the first syntax or reference error.
/// Never panics; returns an empty `Vec` when the diagram compiles cleanly.
#[must_use]
pub fn diagnose(source: &str, options: Options<'_>) -> Vec<Error> {
    parse::diagnose_document(source, options, &[])
}

impl Compiler {
    /// Diagnose an arbitrary diagram (including `subcircuit` definitions),
    /// collecting all recoverable diagnostics in one pass.
    #[must_use]
    pub fn diagnose(&mut self, source: &str, options: Options<'_>) -> Vec<Error> {
        if !source.contains("subcircuit") {
            return parse::diagnose_document(source, options, &[]);
        }
        match self.compile_with(source, options) {
            Ok(_) => Vec::new(),
            Err(e) => vec![e],
        }
    }
}
