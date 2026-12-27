//! Rich error reporting, diagnostic sub-codes, typo hints, multi-error collection,
//! and pure-geometry label-overlap auditing with zero external dependencies.

use super::*;
use std::fmt::Write;

/// Stable fine-grained diagnostic sub-codes matching `@schemd/core/diagnostics`.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Subcode {
    /// Two component bodies overlap.
    Overlap,
    /// A wire passes too close to or through a component body.
    WireAgainstBody,
    /// A wire passes too close to an unconnected component pin.
    WireAgainstFreePin,
    /// No orthogonal route could be found between endpoints.
    WireNoRoute,
    /// A wire violates clearance constraints.
    WireTooClose,
    /// Two separate-net wires intersect illegally.
    WireRouteIntersects,
    /// A wire endpoint marker intersects another element.
    WireMarkerIntersects,
    /// Too many bridges are packed into one segment span.
    WireBridgeCrowded,
    /// Orthogonal wire crossing limit exceeded.
    WireCrossingLimit,
    /// Router work budget exceeded.
    WireComplexityLimit,
    /// A routed wire extends outside explicit sheet bounds.
    WireOutOfBounds,
    /// A component extends outside explicit sheet bounds.
    ComponentOutOfBounds,
    /// Sheet bounds exceed the allowed maximum dimensions.
    SheetTooLarge,
    /// Unknown component kind identifier.
    UnknownKind,
    /// Reference to an undeclared component identifier.
    UnknownComponent,
    /// Reference to a port that does not exist on the component.
    InvalidPort,
    /// A wire connects a component directly to itself on the same pin or illegal loop.
    SelfConnection,
    /// A reference names the same terminal twice.
    SelfAnnotation,
    /// A current between two components has no wire to follow.
    MissingCurrentBranch,
    /// A current between two components has more than one wire to follow.
    AmbiguousCurrentBranch,
    /// A reference repeats an earlier one on the same side and position.
    CompetingAnnotation,
    /// The number of references exceeds `Limits::annotations`.
    AnnotationLimit,
    /// Duplicate component identifier.
    DuplicateId,
    /// Duplicate option key in a bracketed attribute list.
    DuplicateOption,
    /// Invalid or unrecognized option value.
    MalformedOption,
    /// Invalid color token or CSS color literal.
    InvalidColor,
    /// Missing required color token.
    MissingColor,
    /// Bus net requires an explicit `width=...` attribute.
    BusWidthRequired,
    /// Conflicting bus widths on connected wires.
    BusWidthMismatch,
    /// Circular dependency between relative placements.
    PlacementCycle,
    /// Relative placement chain exceeds maximum depth.
    PlacementDepthLimit,
    /// Relative placement references an unknown component.
    PlacementUnknownRef,
    /// Relative placement references an invalid port.
    PlacementInvalidPort,
    /// Component placement references itself.
    PlacementSelfRef,
    /// Relative placement specifies a negative gap.
    PlacementNegativeGap,
    /// Invalid subcircuit definition, expansion, or unsupported usage.
    SubcircuitError,
    /// Source document declares no components.
    EmptyDocument,
    /// Malformed declaration or statement syntax.
    InvalidSource,
    /// Invalid sheet or fence options.
    InvalidOptions,
    /// Serialized SVG exceeded `Limits::svg_output_bytes`.
    SvgByteLimit,
    /// Uncategorized diagnostic.
    Other,
}

impl Subcode {
    /// Kebab-case identifier matching `@schemd/core/diagnostics`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Overlap => "overlap",
            Self::WireAgainstBody => "wire-against-body",
            Self::WireAgainstFreePin => "wire-against-free-pin",
            Self::WireNoRoute => "wire-no-route",
            Self::WireTooClose => "wire-too-close",
            Self::WireRouteIntersects => "wire-route-intersects",
            Self::WireMarkerIntersects => "wire-marker-intersects",
            Self::WireBridgeCrowded => "wire-bridge-crowded",
            Self::WireCrossingLimit => "wire-crossing-limit",
            Self::WireComplexityLimit => "wire-complexity-limit",
            Self::WireOutOfBounds => "wire-out-of-bounds",
            Self::ComponentOutOfBounds => "component-out-of-bounds",
            Self::SheetTooLarge => "sheet-too-large",
            Self::UnknownKind => "unknown-kind",
            Self::UnknownComponent => "unknown-component",
            Self::InvalidPort => "invalid-port",
            Self::SelfConnection => "self-connection",
            Self::SelfAnnotation => "self-annotation",
            Self::MissingCurrentBranch => "missing-current-branch",
            Self::AmbiguousCurrentBranch => "ambiguous-current-branch",
            Self::CompetingAnnotation => "competing-annotation",
            Self::AnnotationLimit => "annotation-limit",
            Self::DuplicateId => "duplicate-id",
            Self::DuplicateOption => "duplicate-option",
            Self::MalformedOption => "malformed-option",
            Self::InvalidColor => "invalid-color",
            Self::MissingColor => "missing-color",
            Self::BusWidthRequired => "bus-width-required",
            Self::BusWidthMismatch => "bus-width-mismatch",
            Self::PlacementCycle => "placement-cycle",
            Self::PlacementDepthLimit => "placement-depth-limit",
            Self::PlacementUnknownRef => "placement-unknown-ref",
            Self::PlacementInvalidPort => "placement-invalid-port",
            Self::PlacementSelfRef => "placement-self-ref",
            Self::PlacementNegativeGap => "placement-negative-gap",
            Self::SubcircuitError => "subcircuit-error",
            Self::EmptyDocument => "empty-document",
            Self::InvalidSource => "invalid-source",
            Self::InvalidOptions => "invalid-options",
            Self::SvgByteLimit => "svg-byte-limit",
            Self::Other => "other",
        }
    }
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
        let _ = writeln!(
            out,
            "error[{}/{}]: {}",
            self.code.as_str(),
            self.subcode.as_str(),
            self.message
        );
        if self.line > 0 {
            let line_str = source.lines().nth(self.line - 1);
            let col = self.column.unwrap_or(1);
            let _ = writeln!(out, " --> line {}:{}", self.line, col);
            if let Some(text) = line_str {
                let line_num = self.line.to_string();
                let pad = line_num.len();
                let _ = writeln!(out, "{:>pad$} |", "");
                let _ = writeln!(out, "{line_num} | {text}");
                let start = col.saturating_sub(1);
                let span_len = match (self.column, self.end_column) {
                    (Some(c), Some(e)) if e > c => e - c,
                    _ => text.trim_end().chars().count().saturating_sub(start).max(1),
                };
                let _ = write!(out, "{:>pad$} | ", "");
                for _ in 0..start {
                    out.push(' ');
                }
                for _ in 0..span_len {
                    out.push('^');
                }
                out.push('\n');
            }
        }
        if let Some(hint) = &self.hint {
            let _ = writeln!(out, " = hint: {hint}");
        }
        out
    }
}

/// Render multiple diagnostics against `source` into a single human-readable report.
#[must_use]
pub fn render_diagnostics(source: &str, errors: &[Error]) -> String {
    let mut out = String::new();
    for (i, err) in errors.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&err.render_report(source));
    }
    out
}

/// Find the closest string candidate within Levenshtein edit distance 2 (stack-allocated, zero heap).
pub(crate) fn closest_match<'a>(
    needle: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let a = needle.as_bytes();
    if a.is_empty() || a.len() > 48 {
        return None;
    }
    let mut best: Option<(&'a str, usize)> = None;
    let max_dist = if a.len() <= 3 { 1 } else { 2 };
    for cand in candidates {
        let b = cand.as_bytes();
        if b.len() > 48 || a.len().abs_diff(b.len()) > max_dist {
            continue;
        }
        let d = edit_distance(a, b, max_dist);
        if d <= max_dist && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((cand, d));
            if d == 1 {
                // Keep scanning for a possible case-only distance 0, otherwise 1 is optimal.
            }
        }
    }
    best.map(|(s, _)| s)
}

fn edit_distance(a: &[u8], b: &[u8], limit: usize) -> usize {
    let mut prev = [0u8; 49];
    let mut curr = [0u8; 49];
    for (j, slot) in prev.iter_mut().enumerate().take(b.len() + 1) {
        *slot = j as u8;
    }
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = (i + 1) as u8;
        let mut row_min = curr[0] as usize;
        for (j, &cb) in b.iter().enumerate() {
            let cost = u8::from(!ca.eq_ignore_ascii_case(&cb));
            let v = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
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

/// Compute 1-based column span of a substring slice inside a raw source line.
pub(crate) fn slice_span(raw_line: &str, token: &str) -> (usize, usize) {
    let base = raw_line.as_ptr() as usize;
    let ptr = token.as_ptr() as usize;
    if ptr >= base && ptr <= base + raw_line.len() {
        let byte_off = ptr - base;
        let col = raw_line[..byte_off].chars().count() + 1;
        let len = token.chars().count().max(1);
        (col, col + len)
    } else {
        let lead = raw_line.len() - raw_line.trim_start().len();
        let col = raw_line[..lead].chars().count() + 1;
        (col, col + token.chars().count().max(1))
    }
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
