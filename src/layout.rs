use super::*;
use annotations::span;

/// Parsed component placement strategy stored on [`Document::placements`].
#[derive(Debug)]
pub enum Place<'a> {
    /// Explicit coordinates `at (x, y)`.
    At(Point),
    /// One or more relative placement constraints.
    Relative(Vec<Relation<'a>>),
    /// Automatic draft layout.
    Draft,
}
/// One parsed relative placement relation.
#[derive(Debug)]
pub struct Relation<'a> {
    /// Direction or alignment keyword (e.g. `"right-of"`, `"aligned-y"`).
    pub kind: &'a str,
    /// Target component identifier.
    pub id: &'a str,
    /// Optional target port name.
    pub port: Option<&'a str>,
    /// Optional explicit gap distance.
    pub gap: Option<f64>,
    /// Optional local anchor port (`at <port>`).
    pub at: Option<&'a str>,
}
/// Axis-aligned bounding rectangle in schematic user units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Left edge (`min x`).
    pub l: f64,
    /// Top edge (`min y`).
    pub t: f64,
    /// Right edge (`max x`).
    pub r: f64,
    /// Bottom edge (`max y`).
    pub b: f64,
}
impl Rect {
    pub(crate) const EMPTY: Self = Self {
        l: 0.,
        t: 0.,
        r: 0.,
        b: 0.,
    };
    fn at(p: Point, x: f64, y: f64) -> Self {
        Self {
            l: p.x - x,
            r: p.x + x,
            t: p.y - y,
            b: p.y + y,
        }
    }
    pub(crate) fn grow(&mut self, v: Self) {
        self.l = self.l.min(v.l);
        self.t = self.t.min(v.t);
        self.r = self.r.max(v.r);
        self.b = self.b.max(v.b)
    }
    pub(crate) fn shift(self, p: Point) -> Self {
        Self {
            l: self.l + p.x,
            t: self.t + p.y,
            r: self.r + p.x,
            b: self.b + p.y,
        }
    }
    pub(crate) fn hit(self, q: Self) -> bool {
        self.l < q.r && self.r > q.l && self.t < q.b && self.b > q.t
    }
    fn contains(self, p: Point) -> bool {
        p.x >= self.l && p.x <= self.r && p.y >= self.t && p.y <= self.b
    }
}
/// Positioned text label anchor relative to a component center.
#[derive(Debug)]
pub struct Label<'a> {
    /// Label text (empty when suppressed).
    pub text: &'a str,
    /// Horizontal offset from component center.
    pub x: f64,
    /// Vertical baseline offset from component center.
    pub y: f64,
    /// SVG `text-anchor` value (`"start"`, `"middle"`, or `"end"`).
    pub anchor: &'static str,
}
impl Label<'_> {
    pub(crate) fn horizontal(&self) -> (f64, f64) {
        let half = text_width(self.text, 12., false) / 2.;
        let offset = match self.anchor {
            "start" => half,
            "end" => -half,
            _ => 0.,
        };
        (self.x + offset, half)
    }
}
impl Component<'_> {
    /// Whether wires meet at the centre of this part from any side.
    pub(crate) fn meets(&self) -> bool {
        matches!(self.kind, "junction" | "testpoint")
    }
    /// Whether its text stands at its upper right. Relative placement measures that of a junction above and below it.
    fn beside(&self, centred: bool) -> bool {
        self.kind == "testpoint" || (!centred && self.kind == "junction")
    }
    fn size(&self) -> Point {
        let p = self.half.rotate(self.turn);
        Point {
            x: milli(p.x.abs()),
            y: milli(p.y.abs()),
        }
    }
    /// Resolved `[id, value]` label anchors relative to this component's center.
    #[must_use]
    pub fn text(&self) -> [Label<'_>; 2] {
        self.anchors(false, self.labels, None)
    }
    pub(crate) fn text_with_pos(&self, pos_override: Option<&str>) -> [Label<'_>; 2] {
        self.anchors(false, self.labels, pos_override)
    }
    fn mode(&self, d: Labels) -> &str {
        get(&self.attrs, "labels").unwrap_or(match d {
            Labels::Id => "id",
            Labels::None => "none",
            Labels::Value => "value",
            Labels::Both => "both",
        })
    }
    fn anchors(&self, centred: bool, labels: Labels, pos_override: Option<&str>) -> [Label<'_>; 2] {
        let mode = if self.family == Family::Uml {
            None
        } else {
            Some(self.mode(labels))
        };
        let id = if matches!(mode, Some("both" | "id")) {
            self.id
        } else {
            ""
        };
        let value = if matches!(mode, Some("both" | "value")) {
            self.label
        } else {
            ""
        };
        let both = !id.is_empty() && !value.is_empty();
        let Point { x: w, y: h } = self.size();
        let (x, a, b, anchor) = match pos_override.or_else(|| self.option("label-pos")) {
            Some("top") => (0., -h - if both { 27. } else { 10. }, -h - 10., "middle"),
            Some("bottom") => (0., h + 19., h + if both { 36. } else { 19. }, "middle"),
            Some(side @ ("left" | "right")) => {
                let l = side == "left";
                (
                    if l { -w - 8. } else { w + 8. },
                    if both { -4. } else { 4. },
                    if both { 13. } else { 4. },
                    if l { "end" } else { "start" },
                )
            }
            _ if self.beside(centred) => (10., -27., -10., "start"),
            _ => (0., -h - 10., h + 19., "middle"),
        };
        [
            Label {
                text: id,
                x,
                y: a,
                anchor,
            },
            Label {
                text: value,
                x,
                y: b,
                anchor,
            },
        ]
    }
    /// Component symbol body bounding box in sheet coordinates.
    #[must_use]
    pub fn body(&self) -> Rect {
        let p = self.size();
        Rect::at(self.center, p.x, p.y)
    }
    /// Full component bounding box including both ID and value labels.
    #[must_use]
    pub fn rectangle(&self) -> Rect {
        self.measure(false, Labels::Both)
    }
    fn extent(&self) -> Rect {
        self.measure(false, self.labels)
    }
    fn measure(&self, centred: bool, labels: Labels) -> Rect {
        let mut r = self.body();
        if self.family != Family::Uml {
            let mode = self.mode(labels);
            let pos = self.option("label-pos");
            if !self.beside(centred)
                && mode == "both"
                && pos == Some("auto")
                && self.label.is_empty()
            {
                r.b += 24.
            }
            for label in self.anchors(centred, labels, pos) {
                if label.text.is_empty() {
                    continue;
                }
                let (x, half) = label.horizontal();
                r.grow(Rect::at(
                    self.center.offset(x, label.y - 3.5),
                    half + 4.,
                    8.5,
                ))
            }
        }
        for p in self.ports() {
            r.grow(Rect::at(p.point, 4., 4.))
        }
        let [l, t, right, b] = [r.l, r.t, r.r, r.b].map(milli);
        Rect { l, t, r: right, b }
    }
}
pub(super) fn place(
    parts: &mut [Component<'_>],
    places: &[Place<'_>],
    ids: &HashMap<&str, usize>,
    limit: usize,
) -> Result<()> {
    let mut pending = 0;
    for (c, p) in parts.iter_mut().zip(places) {
        match p {
            Place::At(pt) => c.center = *pt,
            Place::Draft => {}
            Place::Relative(_) => pending += 1,
        }
    }
    if pending == 0 {
        return Ok(());
    }
    let (mut count, mut depth, mut dependents, mut queue) = (
        vec![0u8; parts.len()],
        vec![0; parts.len()],
        vec![Vec::new(); parts.len()],
        Vec::with_capacity(pending),
    );
    for (i, p) in places.iter().enumerate() {
        if let Place::Relative(rs) = p {
            for r in rs {
                let &j = ids.get(r.id).ok_or_else(|| {
                    let mut e = err(
                        Code::Placement,
                        parts[i].line,
                        format!("unknown placement anchor {}", r.id),
                    )
                    .with_subcode(Subcode::PlacementUnknownRef);
                    if let Some(m) = diagnostics::closest_match(r.id, parts.iter().map(|c| c.id)) {
                        e = e.with_hint(format!("did you mean '{m}'?"));
                    }
                    e
                })?;
                if j == i {
                    return Err(err(
                        Code::Placement,
                        parts[i].line,
                        format!("{} cannot be placed relative to itself", parts[i].id),
                    )
                    .with_subcode(Subcode::PlacementSelfRef));
                }
                if matches!(places[j], Place::Relative(_)) {
                    count[i] += 1;
                    dependents[j].push(i);
                }
            }
            if count[i] == 0 {
                queue.push(i);
            }
        }
    }
    let mut extents: Vec<_> = parts
        .iter()
        .map(|c| c.measure(true, Labels::Both))
        .collect();
    let resolve_port = |c: &Component<'_>, name: &str, role: &str, line: usize| -> Result<Point> {
        c.port(name).map(|p| p.point).ok_or_else(|| {
            let valid: Vec<_> = c.ports().map(|p| p.name).collect();
            err(
                Code::Placement,
                line,
                format!("unknown {role} port {}.{name}", c.id),
            )
            .with_subcode(Subcode::PlacementInvalidPort)
            .with_hint(format!("valid ports for {}: {}", c.id, valid.join(", ")))
        })
    };
    while let Some(i) = queue.pop() {
        let Place::Relative(rs) = &places[i] else {
            continue;
        };
        let (line, mut center, own) = (parts[i].line, Point::default(), extents[i]);
        for (k, r) in rs.iter().enumerate() {
            let j = ids[r.id];
            depth[i] = depth[i].max(depth[j] + 1);
            if depth[i] > limit {
                return Err(err(Code::Placement, line, "placement chain too deep")
                    .with_subcode(Subcode::PlacementDepthLimit));
            }
            let (ref_point, rect) = if let Some(name) = r.port {
                let p = resolve_port(&parts[j], name, "anchor", line)?;
                (p, Rect::at(p, 0., 0.))
            } else {
                (parts[j].center, extents[j])
            };
            if k == 0 {
                center = ref_point;
            }
            let offset = match r.at {
                Some(name) => resolve_port(&parts[i], name, "alignment", line)?,
                None => Point::default(),
            };
            match r.kind {
                "right-of" => center.x = rect.r + r.gap.unwrap_or(160.) - own.l,
                "left-of" => center.x = rect.l - r.gap.unwrap_or(160.) - own.r,
                "above" => center.y = rect.t - r.gap.unwrap_or(140.) - own.b,
                "below" => center.y = rect.b + r.gap.unwrap_or(140.) - own.t,
                "aligned-x" => center.x = ref_point.x - offset.x,
                _ => center.y = ref_point.y - offset.y,
            }
        }
        center = Point {
            x: milli(center.x),
            y: milli(center.y),
        };
        parts[i].center = center;
        extents[i] = own.shift(center);
        for &j in &dependents[i] {
            count[j] -= 1;
            if count[j] == 0 {
                queue.push(j);
            }
        }
    }
    if let Some(i) = count.iter().position(|&x| x != 0) {
        return Err(err(Code::Placement, parts[i].line, "cyclic placement")
            .with_subcode(Subcode::PlacementCycle));
    }
    Ok(())
}
/// Marker priority for successive routing attempts.
#[derive(Clone, Copy, PartialEq)]
enum First {
    /// Those with a triangle or a diamond at a test point.
    Long,
    /// Other markers at junctions or test points need their own side.
    Short,
    Both,
}
impl First {
    /// The choices left after this one.
    fn rest(self) -> &'static [Self] {
        match self {
            Self::Long => &[Self::Short, Self::Both],
            Self::Short => &[Self::Both],
            Self::Both => &[],
        }
    }
}
const CELL: f64 = 128.;
fn cell(v: f64) -> i32 {
    (v / CELL).floor() as i32
}
pub(super) struct SpanIndex {
    boxes: Vec<(Rect, usize)>,
    right: Vec<f64>,
    orig: (i32, i32),
    dims: (usize, usize),
    offs: Vec<u32>,
    items: Vec<u32>,
}
impl SpanIndex {
    #[inline(never)]
    pub(super) fn new(mut boxes: Vec<(Rect, usize)>) -> Self {
        math::sort_slice(&mut boxes, |a, b| {
            a.0.l.total_cmp(&b.0.l).then(a.1.cmp(&b.1))
        });
        let (mut edge, mut ov, mut right) =
            (f64::NEG_INFINITY, 0usize, Vec::with_capacity(boxes.len()));
        let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
        for &(r, _) in &boxes {
            ov += usize::from(r.l < edge);
            edge = edge.max(r.r);
            right.push(edge);
            top = top.min(r.t);
            bottom = bottom.max(r.b);
        }
        let (x0, y0) = (boxes.first().map_or(0, |b| cell(b.0.l)), cell(top));
        let (mut offs, mut items, mut dims) = (Vec::new(), Vec::new(), (0, 0));
        if boxes.len() > 16 && ov > 8 {
            let (gw, gh) = (
                (i64::from(cell(edge)) - i64::from(x0) + 1) as usize,
                (i64::from(cell(bottom)) - i64::from(y0) + 1) as usize,
            );
            if gw.saturating_mul(gh) <= 16_384
                && boxes
                    .iter()
                    .all(|&(r, _)| (cell(r.r) - cell(r.l) + 1) * (cell(r.b) - cell(r.t) + 1) <= 64)
            {
                dims = (gw, gh);
                offs.resize(gw * gh + 1, 0);
                let visit = |r: Rect, f: &mut dyn FnMut(usize)| {
                    for cy in cell(r.t)..=cell(r.b) {
                        let row = (cy - y0) as usize * gw;
                        for cx in cell(r.l)..=cell(r.r) {
                            f(row + (cx - x0) as usize);
                        }
                    }
                };
                for &(r, _) in &boxes {
                    visit(r, &mut |c| offs[c] += 1);
                }
                for i in 1..offs.len() {
                    offs[i] += offs[i - 1];
                }
                items.resize(*offs.last().unwrap() as usize, 0);
                // Fill backwards, turning cell ends into starts in place.
                for (idx, &(r, _)) in boxes.iter().enumerate().rev() {
                    visit(r, &mut |c| {
                        offs[c] -= 1;
                        items[offs[c] as usize] = idx as u32;
                    });
                }
            }
        }
        Self {
            boxes,
            right,
            orig: (x0, y0),
            dims,
            offs,
            items,
        }
    }
    #[inline(never)]
    pub(super) fn query(
        &self,
        area: Rect,
        line: usize,
        work: &mut usize,
        visit: &mut dyn FnMut(Rect, usize) -> bool,
    ) -> Result<bool> {
        if self.boxes.is_empty() {
            return Ok(false);
        }
        let mut check = |rect: Rect, i: usize| -> Result<bool> {
            *work = work
                .checked_sub(1)
                .ok_or_else(|| err(Limit, line, "geometry comparison limit"))?;
            Ok(rect.hit(area) && visit(rect, i))
        };
        if !self.offs.is_empty() {
            let ((ox, oy), (gw, gh)) = (self.orig, self.dims);
            let qx0 = cell(area.l).max(ox);
            let qx1 = cell(area.r).min(ox + gw as i32 - 1);
            let qy0 = cell(area.t).max(oy);
            let qy1 = cell(area.b).min(oy + gh as i32 - 1);
            if qx0 > qx1 || qy0 > qy1 {
                return Ok(false);
            }
            if (i64::from(qx1) - i64::from(qx0) + 1) * (i64::from(qy1) - i64::from(qy0) + 1) <= 64 {
                for cy in qy0..=qy1 {
                    let row = (cy - oy) as usize * gw;
                    for cx in qx0..=qx1 {
                        let c = row + (cx - ox) as usize;
                        for &bi in &self.items[self.offs[c] as usize..self.offs[c + 1] as usize] {
                            let (rect, i) = self.boxes[bi as usize];
                            if (cx == qx0 || rect.l >= (cx as f64) * CELL)
                                && (cy == qy0 || rect.t >= (cy as f64) * CELL)
                                && check(rect, i)?
                            {
                                return Ok(true);
                            }
                        }
                    }
                }
                return Ok(false);
            }
        }
        let start = self.right.partition_point(|&x| x <= area.l);
        for &(rect, i) in &self.boxes[start..] {
            if rect.l >= area.r {
                break;
            }
            if check(rect, i)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
struct Index {
    bodies: SpanIndex,
    labels: SpanIndex,
    work: usize,
}
impl Index {
    fn query(
        &mut self,
        area: Rect,
        line: usize,
        mut visit: impl FnMut(Rect, usize) -> bool,
    ) -> Result<bool> {
        self.bodies.query(area, line, &mut self.work, &mut visit)
    }
}
#[path = "grid.rs"]
mod grid;
use grid::{Grid, RouterScratch};
fn ortho(
    a: Port<'_>,
    b: Port<'_>,
    [s, t]: [Point; 2],
    index: &mut Index,
    grid: Grid<'_, '_>,
    scratch: &mut RouterScratch,
) -> Result<Vec<Point>> {
    let line = grid.line;
    if let Some(side) = grid.branch {
        if side == Branch::End {
            let mut path = grid.path(b.point, t, s, a.point, index, scratch)?;
            path.reverse();
            return Ok(path);
        }
        return grid.path(a.point, s, t, b.point, index, scratch);
    }
    if (s.x == t.x && a.point.x == s.x && t.x == b.point.x)
        || (s.y == t.y && a.point.y == s.y && t.y == b.point.y)
    {
        let own = span(a.point, b.point);
        let rect = own.pad(0.01);
        let forward = |p: Port<'_>, q: Port<'_>| {
            (q.point.x - p.point.x) * p.normal.x + (q.point.y - p.point.y) * p.normal.y >= 0.
        };
        // At a junction or a test point a marker has a side of its own.
        let stacked = grid.owners.iter().any(|&i| grid.parts[i].meets())
            && grid.runs().any(|(marked, run)| {
                let x = run.r.min(own.r) - run.l.max(own.l);
                let y = run.b.min(own.b) - run.t.max(own.t);
                (marked || grid.marked)
                    && x.min(y) >= 0.
                    && x + y > 0.
                    && !(run.contains(a.point) && run.contains(b.point))
            });
        // The line may lead through the text of a test point, which `Grid::path` goes round.
        let covered = index
            .labels
            .query(rect, line, &mut index.work, &mut |l, _| {
                !l.inside(s) && !l.inside(t)
            })?;
        if !stacked
            && !covered
            && forward(a, b)
            && forward(b, a)
            && !index.query(rect, line, |r, _| {
                !r.contains(a.point) && !r.contains(b.point)
            })?
        {
            return Ok(vec![a.point, b.point]);
        }
    }
    if (s.x, s.y) > (t.x, t.y) && a.normal != Point::default() && b.normal != Point::default() {
        let mut path = grid.path(b.point, t, s, a.point, index, scratch)?;
        path.reverse();
        Ok(path)
    } else {
        grid.path(a.point, s, t, b.point, index, scratch)
    }
}
pub(super) fn route<'a>(
    parts: &[Component<'a>],
    wires: &mut [Wire<'a>],
    annotations: &mut [Annotation<'a>],
    o: Options<'_>,
) -> Result<Sheet> {
    let bounds = o.bounds.map(|(w, h)| Rect {
        l: 0.,
        t: 0.,
        r: w as f64,
        b: h as f64,
    });
    let mut extent = parts[0].extent();
    let mut boxes = Vec::with_capacity(parts.len());
    for (i, c) in parts.iter().enumerate() {
        let e = c.extent();
        if c.center.x.abs() > 1048576.
            || c.center.y.abs() > 1048576.
            || bounds.is_some_and(|b| e.l < b.l || e.r > b.r || e.t < b.t || e.b > b.b)
        {
            return Err(
                err(Geometry, c.line, format!("{} is outside the sheet", c.id))
                    .with_subcode(Subcode::ComponentOutOfBounds)
                    .with_hint("widen bounds or use bounds=\"auto\""),
            );
        }
        extent.grow(e);
        boxes.push((c.body(), i))
    }
    let mut labels = Vec::new();
    for (i, c) in parts.iter().enumerate() {
        if c.kind == "testpoint" {
            for label in c.obstacles() {
                labels.extend([(label, i), (label.pad(-4.), i)])
            }
        }
    }
    let mut index = Index {
        bodies: SpanIndex::new(boxes),
        labels: SpanIndex::new(labels),
        work: o.limits.work,
    };
    for (i, c) in parts.iter().enumerate() {
        let body = c.body();
        if index.query(body, c.line, |r, j| {
            if j >= i {
                return false;
            }
            let nested = |outer: Rect, inner: Rect| {
                outer.l < inner.l && outer.r > inner.r && outer.t < inner.t && outer.b > inner.b
            };
            !(parts[j].family == Family::Uml && nested(r, body)
                || c.family == Family::Uml && nested(body, r))
        })? {
            return Err(err(
                Geometry,
                c.line,
                format!("{} overlaps another component", c.id),
            )
            .with_subcode(Subcode::Overlap)
            .with_hint("move one of the overlapping components or increase placement spacing"));
        }
    }
    let mut term_pts = Vec::with_capacity(wires.len() * 2);
    for (wi, w) in wires.iter().enumerate() {
        if w.curve == Curve::Ortho && w.option("relation").is_none() {
            if let Some(net) = w.net {
                for term in [w.from, w.to] {
                    let p = parts[term.component].port(term.port).unwrap().point;
                    term_pts.push((
                        (p.x / 10.).floor() as i32,
                        (p.y / 10.).floor() as i32,
                        p.x,
                        p.y,
                        net,
                        wi,
                    ));
                }
            }
        }
    }
    if term_pts.len() >= 2 {
        math::sort_slice(&mut term_pts, |a, b| {
            a.0.cmp(&b.0)
                .then(a.1.cmp(&b.1))
                .then(a.2.total_cmp(&b.2))
                .then(a.3.total_cmp(&b.3))
                .then(a.4.cmp(&b.4))
                .then(a.5.cmp(&b.5))
        });
        term_pts.dedup_by(|b, a| b.2 == a.2 && b.3 == a.3 && b.4 == a.4);
        let mut bad = usize::MAX;
        let mut check = |a: (i32, i32, f64, f64, usize, usize),
                         b: (i32, i32, f64, f64, usize, usize),
                         work: &mut usize|
         -> Result<()> {
            *work = work.checked_sub(1).ok_or_else(|| {
                err(
                    Limit,
                    wires[a.5.max(b.5)].line,
                    "clearance comparison limit",
                )
            })?;
            let (dx, dy) = (a.2 - b.2, a.3 - b.3);
            if a.4 != b.4 && dx * dx + dy * dy < 100. {
                bad = bad.min(a.5.max(b.5));
            }
            Ok(())
        };
        let (mut start, mut next) = (0, 0);
        while start < term_pts.len() {
            let (cx, cy) = (term_pts[start].0, term_pts[start].1);
            let mut end = start + 1;
            while end < term_pts.len() && term_pts[end].0 == cx && term_pts[end].1 == cy {
                end += 1;
            }
            for i in start..end {
                for j in i + 1..end {
                    check(term_pts[i], term_pts[j], &mut index.work)?;
                }
            }
            // The lower bound in the next column only moves forward.
            next = next.max(end);
            while next < term_pts.len() && (term_pts[next].0, term_pts[next].1) < (cx + 1, cy - 1) {
                next += 1;
            }
            for (nx, mut k) in [(cx, end), (cx + 1, next)] {
                while k < term_pts.len() && term_pts[k].0 == nx && term_pts[k].1 <= cy + 1 {
                    for &a in &term_pts[start..end] {
                        check(a, term_pts[k], &mut index.work)?;
                    }
                    k += 1;
                }
            }
            start = end;
        }
        if bad != usize::MAX {
            return Err(err(
                Routing,
                wires[bad].line,
                "insufficient terminal clearance between nets",
            )
            .with_subcode(Subcode::WireTooClose));
        }
    }
    let mut exits = HashMap::new();
    if !index.labels.boxes.is_empty() {
        for w in wires.iter().filter(|w| w.curve == Curve::Ortho) {
            for term in [w.from, w.to] {
                let std::collections::hash_map::Entry::Vacant(slot) = exits.entry(term) else {
                    continue;
                };
                let c = &parts[term.component];
                let pin = c.port(term.port).unwrap();
                let p = pin.point;
                let mut q = c.escape(pin, bounds);
                index
                    .labels
                    .query(span(p, q), w.line, &mut index.work, &mut |r, _| {
                        if r.hit(span(p, q)) {
                            if p.x <= r.l {
                                q.x = r.l;
                            } else if p.x >= r.r {
                                q.x = r.r;
                            } else if p.y <= r.t {
                                q.y = r.t;
                            } else if p.y >= r.b {
                                q.y = r.b;
                            }
                        }
                        false
                    })?;
                slot.insert(q);
            }
        }
    }
    let escape = |t: Terminal<'_>, pin: Port<'_>| {
        exits
            .get(&t)
            .copied()
            .unwrap_or_else(|| parts[t.component].escape(pin, bounds))
    };
    let tree = wires
        .iter()
        .enumerate()
        .any(|(i, w)| w.net != Some(i) && w.curve == Curve::Ortho);
    let key = |t: Terminal<'_>| {
        let c = &parts[t.component];
        let p = escape(t, c.port(t.port).unwrap());
        ((p.x * 1000.).round() as i64, (p.y * 1000.).round() as i64)
    };
    let order = |w: &Wire<'a>, first: First| {
        let (a, b) = (key(w.from), key(w.to));
        let (start, end) = w.markers();
        let ends = [(w.from, start), (w.to, end)];
        let long = ends.iter().any(|(t, m)| {
            parts[t.component].kind == "testpoint" && matches!(*m, "triangle" | "diamond")
        });
        let alone = ends
            .iter()
            .any(|(t, m)| parts[t.component].meets() && *m != "none");
        let early = if long {
            first != First::Short
        } else {
            first != First::Long && alone
        };
        let look = (
            w.label(),
            start,
            end,
            w.color,
            w.option("width"),
            w.dashed(),
        );
        (!early, a.min(b), a.max(b), a > b, look)
    };
    // Trunks depend on earlier wires. Keep source order except for loops,
    // test points and retries in other nets.
    let has_trunk = wires.iter().any(|w| w.trunk.is_some());
    let num_nets = if has_trunk {
        wires
            .iter()
            .filter_map(|w| w.net)
            .max()
            .map_or(0, |m| m + 1)
    } else {
        0
    };
    let (mut kept, mut trunks) = (vec![false; num_nets], vec![false; num_nets]);
    if has_trunk {
        for w in wires.iter() {
            if let Some(n) = w.net {
                trunks[n] |= w.trunk.is_some();
                kept[n] = true;
            }
        }
        for (w, looped) in wires.iter().zip(super::net::looped(wires)) {
            if let Some(n) = w.net {
                if looped
                    || [w.from, w.to]
                        .iter()
                        .any(|t| parts[t.component].kind == "testpoint")
                {
                    kept[n] = trunks[n];
                }
            }
        }
    }
    let is_kept =
        |kept: &[bool], net: Option<usize>| net.is_some_and(|n| kept.get(n) == Some(&true));
    let arrange = |wires: &mut [Wire<'a>], kept: &[bool]| {
        math::sort_by_cached_key(wires, |w| {
            if is_kept(kept, w.net) {
                (None, w.ordinal, None)
            } else {
                (Some(w.net), 0, Some(order(w, First::Long)))
            }
        })
    };
    if tree {
        arrange(wires, &kept)
    }
    let mut attached = HashMap::new();
    let mut leads = Vec::new();
    let bent = tree
        || wires.iter().any(|w| {
            if w.curve != Curve::Ortho {
                return false;
            }
            let a = parts[w.from.component].port(w.from.port).unwrap();
            let b = parts[w.to.component].port(w.to.port).unwrap();
            a.point.x != b.point.x && a.point.y != b.point.y
        });
    if bent {
        for w in wires.iter().filter(|w| w.curve == Curve::Ortho) {
            for term in [w.from, w.to] {
                let c = &parts[term.component];
                let pin = c.port(term.port).unwrap();
                leads.push((w.net, pin.point, escape(term, pin)))
            }
        }
    }

    let mut fixed = Vec::new();
    for w in wires.iter().filter(|w| w.curve != Curve::Ortho) {
        if let (Some(a), Some(b)) = (
            parts[w.from.component].port(w.from.port),
            parts[w.to.component].port(w.to.port),
        ) {
            if w.curve == Curve::Bezier {
                let (mx, mut prev) = (milli((a.point.x + b.point.x) / 2.), a.point);
                for step in 1..=24 {
                    let t = step as f64 / 24.;
                    let s = 1. - t;
                    let mix = |p0, p1, p2, p3| {
                        milli(
                            s * s * s * p0
                                + 3. * s * s * t * p1
                                + 3. * s * t * t * p2
                                + t * t * t * p3,
                        )
                    };
                    let cur = Point {
                        x: mix(a.point.x, mx, mx, b.point.x),
                        y: mix(a.point.y, a.point.y, b.point.y, b.point.y),
                    };
                    if cur != prev {
                        fixed.push((w.net, prev, cur));
                        prev = cur;
                    }
                }
            } else {
                fixed.push((w.net, a.point, b.point));
            }
        }
    }

    let mut far = Vec::new();
    for w in wires.iter().filter(|w| w.curve == Curve::Ortho) {
        let (start, end) = w.markers();
        for (term, marker) in [(w.from, start), (w.to, end)] {
            let c = &parts[term.component];
            if c.kind == "testpoint" && matches!(marker, "triangle" | "diamond") {
                far.push((w.net, w.ordinal, c.center))
            }
        }
    }

    let mut scratch = RouterScratch::default();
    let mut i = 0;
    let mut start = 0;
    let mut first = First::Long;
    let mut spare = o.limits.work;
    let mut refund = |index: &mut Index, to: usize| {
        if let Some(left) = spare.checked_sub(to - index.work) {
            (spare, index.work) = (left, to)
        }
    };
    let whole = index.work;
    let mut before = whole;
    while i < wires.len() {
        if wires[i].net != wires[start].net {
            (start, first, before) = (i, First::Long, index.work)
        }
        let (previous, rest) = wires.split_at(i);
        let w = &rest[0];
        let resolve = |t: Terminal<'_>| {
            parts[t.component]
                .port(t.port)
                .map(|p| Port {
                    name: if p.name == "node" { "node" } else { "" },
                    point: p.point,
                    normal: p.normal,
                })
                .ok_or_else(|| err(Reference, w.line, "unresolved terminal"))
        };
        let (a, b) = (resolve(w.from)?, resolve(w.to)?);
        let mut branch = w.trunk;
        if tree && w.curve == Curve::Ortho && w.option("relation").is_none() {
            let seen_a = attached.insert(w.from, i).is_some();
            let seen_b = attached.insert(w.to, i).is_some();
            if !seen_a && seen_b && w.markers().1 == "none" {
                branch = Some(Branch::End)
            }
            if seen_a && !seen_b && w.markers().0 == "none" {
                branch = Some(Branch::Start)
            }
        }
        let beside = branch.filter(|side| {
            let end = if *side == Branch::Start { w.from } else { w.to };
            parts[end.component].meets()
        });
        if beside.is_some() {
            branch = None
        }
        let points = match w.curve {
            Curve::Line => vec![a.point, b.point],
            Curve::Bezier => {
                let x = milli((a.point.x + b.point.x) / 2.);
                vec![
                    a.point,
                    Point { x, y: a.point.y },
                    Point { x, y: b.point.y },
                    b.point,
                ]
            }
            Curve::Ortho => {
                let grid = |branch| Grid {
                    parts,
                    previous,
                    branch,
                    leads: &leads,
                    fixed: &fixed,
                    far: &far,
                    bounds,
                    line: w.line,
                    wire: w.ordinal,
                    marked: w.markers() != ("none", "none"),
                    owners: [w.from.component, w.to.component],
                    net: w.net,
                };
                let blocked = |r: &Result<Vec<Point>>| {
                    r.as_ref().is_err_and(|e| e.subcode == Subcode::WireNoRoute)
                };
                let work = index.work;
                let ends = [escape(w.from, a), escape(w.to, b)];
                let mut found = ortho(a, b, ends, &mut index, grid(branch), &mut scratch);
                if beside.is_some() && blocked(&found) {
                    refund(&mut index, work);
                    found = ortho(a, b, ends, &mut index, grid(beside), &mut scratch)
                }
                if blocked(&found) && tree && !is_kept(&kept, w.net) {
                    // Draw the whole net again with other wires first.
                    let end = i + rest.iter().take_while(|r| r.net == w.net).count();
                    let next = first.rest().iter().copied().find(|&next| {
                        let mut rank: Vec<_> = (start..end).collect();
                        math::sort_by_cached_key(&mut rank, |&k| order(&wires[k], next));
                        !rank.is_sorted()
                    });
                    if let Some(next) = next {
                        first = next;
                        math::sort_by_cached_key(&mut wires[start..end], |w| order(w, next));
                        attached.retain(|_, &mut j| j < start);
                        refund(&mut index, before);
                        i = start;
                        continue;
                    }
                }
                let again = || {
                    let twice = |p: &Wire<'_>| {
                        p.curve == Curve::Ortho
                            && ((p.from, p.to) == (w.from, w.to)
                                || (p.to, p.from) == (w.from, w.to))
                    };
                    tree && w.option("relation").is_none() && previous.iter().any(twice)
                };
                if blocked(&found) && again() {
                    if let Some(path) = grid(None).follow(a.point, b.point, &mut index)? {
                        found = Ok(path)
                    }
                }
                if blocked(&found) && tree && kept != trunks {
                    kept.clone_from(&trunks);
                    arrange(wires, &kept);
                    attached.clear();
                    refund(&mut index, whole);
                    (i, start, first, before) = (0, 0, First::Long, index.work);
                    continue;
                }
                found?
            }
        };
        wires[i].points = points
            .into_iter()
            .map(|p| Point {
                x: milli(p.x),
                y: milli(p.y),
            })
            .collect();
        i += 1
    }
    for w in wires.iter() {
        if let Some(l) = w.label_rect() {
            extent.grow(l)
        }
        for &p in &w.points {
            extent.grow(Rect::at(p, 0., 0.))
        }
    }
    if tree {
        math::sort_slice(wires, |a, b| a.ordinal.cmp(&b.ordinal))
    }
    crossings(wires, index.work, o.limits.wire_crossings)?;
    if !annotations.is_empty() {
        annotations::place(annotations, parts, wires, o)?;
        for a in annotations {
            extent.grow(a.mark.rect)
        }
    }
    if let Some((w, h)) = o.bounds {
        return Ok(Sheet {
            x: 0.,
            y: 0.,
            width: w as f64,
            height: h as f64,
        });
    }
    // A sheet below the smallest size grows evenly on both sides.
    let axis = |from: f64, to: f64| {
        let from = milli(from).floor() - 24.;
        let size = milli(to).ceil() + 24. - from;
        (from - ((64. - size).max(0.) / 2.).floor(), size.max(64.))
    };
    let (x, width) = axis(extent.l, extent.r);
    let (y, height) = axis(extent.t, extent.b);
    Ok(Sheet {
        x,
        y,
        width,
        height,
    })
}

// Sweep by x. Sorted inputs need only a small active set on a long chain.
#[inline(never)]
fn crossings(wires: &mut [Wire<'_>], mut work: usize, mut remaining: usize) -> Result<()> {
    if wires.len() < 2
        || wires.iter().all(|w| {
            w.curve == Curve::Ortho && w.points.len() == 2 && w.points[0].y == w.points[1].y
        })
    {
        return Ok(());
    }
    let mut segments = Vec::with_capacity(wires.len());
    for (i, w) in wires.iter().enumerate() {
        if w.curve == Curve::Bezier || w.option("relation").is_some() {
            continue;
        }
        for (j, p) in w.points.windows(2).enumerate() {
            let (a, b) = (p[0], p[1]);
            segments.push((a.x.min(b.x), a.x.max(b.x), i, j, a, b));
        }
    }
    // Ties keep source order, so the line of a limit error does not depend on the sort.
    math::sort_slice(&mut segments, |a, b| {
        a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)).then(a.3.cmp(&b.3))
    });
    let mut rank = vec![0usize; wires.len()];
    for (at, i) in net::paint_order(wires).into_iter().enumerate() {
        rank[i] = at;
    }
    let mut joins = Vec::<(u64, u64, usize, Point)>::new();
    let mut active = Vec::<usize>::new();
    // Straight wires that touch. As in `@schemd/core`, the first pair in source order is reported.
    let mut touch: Option<(usize, usize)> = None;
    for (idx, &(left, _, i, s, a, b)) in segments.iter().enumerate() {
        active.retain(|&k| segments[k].1 >= left);
        work = match work.checked_sub(active.len()) {
            Some(left) => left,
            None if touch.is_some() => break,
            None => return Err(err(Limit, wires[i].line, "wire comparison limit")),
        };
        for &other in &active {
            let (_, _, j, t, c, d) = segments[other];
            let same_net = wires[i].net == wires[j].net;
            if wires[i].curve == Curve::Ortho
                && wires[j].curve == Curve::Ortho
                && (!same_net || i != j)
            {
                if touch.is_some() {
                    continue;
                }
                let (v, seg, p, q, r, z) = if a.x == b.x {
                    (i, s, a, b, c, d)
                } else {
                    (j, t, c, d, a, b)
                };
                if p.x == q.x && r.y == z.y && p.x > r.x.min(z.x) && p.x < r.x.max(z.x) {
                    let (lo, hi) = (p.y.min(q.y), p.y.max(q.y));
                    if same_net && r.y > lo && r.y < hi {
                        remaining = remaining
                            .checked_sub(1)
                            .ok_or_else(|| err(Limit, wires[i].line, "wire crossing limit"))?;
                        let pt = Point { x: p.x, y: r.y };
                        joins.push((
                            pt.x.to_bits(),
                            pt.y.to_bits(),
                            if rank[i] > rank[j] { i } else { j },
                            pt,
                        ));
                    } else if !same_net && r.y >= lo + 5. && r.y <= hi - 5. {
                        remaining = remaining
                            .checked_sub(1)
                            .ok_or_else(|| err(Limit, wires[v].line, "wire crossing limit"))?;
                        wires[v].bridges.push((seg, Point { x: p.x, y: r.y }));
                    }
                }
            } else if !same_net
                && wires[i].curve == Curve::Line
                && wires[j].curve == Curve::Line
                && a.y.min(b.y) <= c.y.max(d.y)
                && c.y.min(d.y) <= a.y.max(b.y)
            {
                let side = |a: Point, b: Point, c: Point| {
                    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
                };
                if side(a, b, c) * side(a, b, d) <= 0. && side(c, d, a) * side(c, d, b) <= 0. {
                    let pair = (i.min(j), i.max(j));
                    touch = Some(touch.map_or(pair, |t| t.min(pair)));
                }
            }
        }
        active.push(idx);
    }
    if let Some((_, later)) = touch {
        return Err(err(
            Routing,
            wires[later].line,
            "separate straight wires touch or cross",
        )
        .with_subcode(Subcode::WireRouteIntersects)
        .with_hint("use [ortho] for obstacle-avoiding orthogonal routes with bridges"));
    }
    math::sort_slice(&mut joins, |a, b| {
        a.0.cmp(&b.0)
            .then(a.1.cmp(&b.1))
            .then(rank[b.2].cmp(&rank[a.2]))
    });
    joins.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    for (_, _, owner, pt) in joins {
        wires[owner].joins.push(pt);
    }
    for w in wires.iter_mut().filter(|w| !w.bridges.is_empty()) {
        let pts = &w.points;
        math::sort_slice(&mut w.bridges, |(i, p), (j, q)| {
            i.cmp(j).then_with(|| {
                if pts[*i].y < pts[*i + 1].y {
                    p.y.total_cmp(&q.y)
                } else {
                    q.y.total_cmp(&p.y)
                }
            })
        });
        w.bridges
            .dedup_by(|a, b| a.0 == b.0 && (a.1.y - b.1.y).abs() < 10.);
    }
    Ok(())
}
