use super::*;
use std::collections::HashMap;

pub(super) enum Place<'a> {
    At(Point),
    Relative(Vec<Relation<'a>>),
    Draft,
}
pub(super) struct Relation<'a> {
    pub kind: &'a str,
    pub id: &'a str,
    pub port: Option<&'a str>,
    pub gap: Option<f64>,
    pub at: Option<&'a str>,
}
#[derive(Clone, Copy)]
struct Rect {
    l: f64,
    t: f64,
    r: f64,
    b: f64,
}
impl Rect {
    fn at(p: Point, x: f64, y: f64) -> Self {
        Self {
            l: p.x - x,
            r: p.x + x,
            t: p.y - y,
            b: p.y + y,
        }
    }
    fn grow(&mut self, v: Self) {
        self.l = self.l.min(v.l);
        self.t = self.t.min(v.t);
        self.r = self.r.max(v.r);
        self.b = self.b.max(v.b)
    }
    fn shift(self, p: Point) -> Self {
        Self {
            l: self.l + p.x,
            t: self.t + p.y,
            r: self.r + p.x,
            b: self.b + p.y,
        }
    }
    fn hit(self, q: Self) -> bool {
        self.l < q.r && self.r > q.l && self.t < q.b && self.b > q.t
    }
    fn contains(self, p: Point) -> bool {
        p.x >= self.l && p.x <= self.r && p.y >= self.t && p.y <= self.b
    }
}
pub(crate) struct Label<'a> {
    pub text: &'a str,
    pub x: f64,
    pub y: f64,
    pub anchor: &'static str,
}
impl Component<'_> {
    fn size(&self) -> Point {
        let p = self.half.rotate(self.turn);
        Point {
            x: p.x.abs(),
            y: p.y.abs(),
        }
    }
    pub(crate) fn text(&self) -> [Label<'_>; 2] {
        let mode = self.option("labels");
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
        let (x, a, b, anchor) = match self.option("label-pos") {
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
            _ if self.kind == "junction" => (10., -27., -10., "start"),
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
    fn body(&self) -> Rect {
        let p = self.size();
        Rect::at(self.center, p.x, p.y)
    }
    fn extent(&self) -> Rect {
        let mut r = self.body();
        if self.family != Family::Uml {
            if self.kind != "junction"
                && self.option("labels") == Some("both")
                && self.option("label-pos") == Some("auto")
                && self.label.is_empty()
            {
                r.b += 24.
            }
            for label in self.text() {
                if label.text.is_empty() {
                    continue;
                }
                let mut command = false;
                let w = label
                    .text
                    .chars()
                    .filter(|&c| {
                        if c == '\\' {
                            command = true;
                            return true;
                        }
                        if command && c.is_ascii_alphabetic() {
                            return false;
                        }
                        command = false;
                        !matches!(c, '{' | '}' | '_' | '^')
                    })
                    .count() as f64
                    * 8.04;
                let x = label.x
                    + match label.anchor {
                        "start" => w / 2.,
                        "end" => -w / 2.,
                        _ => 0.,
                    };
                r.grow(Rect::at(
                    self.center.offset(x, label.y - 3.5),
                    w / 2. + 4.,
                    8.5,
                ))
            }
        }
        for p in self.ports() {
            r.grow(Rect::at(p.point, 4., 4.))
        }
        r
    }
}
// Topological placement supports forward references without a recursive call stack.
pub(super) fn place(
    parts: &mut [Component<'_>],
    places: &[Place<'_>],
    ids: &HashMap<&str, usize>,
    limit: usize,
) -> Result<()> {
    let mut pending = 0;
    let mut x = 80f64;
    let mut y = 80f64;
    let mut band = 0f64;
    let mut right = 0.;
    let mut draft = false;
    for (c, place) in parts.iter_mut().zip(places) {
        match place {
            Place::At(p) => c.center = *p,
            Place::Relative(_) => pending += 1,
            Place::Draft => {
                let r = c.extent();
                if draft {
                    x = right + 100. - r.l
                }
                if x + r.r > 1040. && draft {
                    x = 80.;
                    y = band + 100. - r.t
                }
                draft = true;
                c.center = Point { x, y };
                right = x + r.r;
                band = band.max(y + r.b)
            }
        }
    }
    if pending == 0 {
        return Ok(());
    }
    let mut count = vec![0u8; parts.len()];
    let mut depth = vec![0; parts.len()];
    let mut dependents = vec![Vec::new(); parts.len()];
    let mut queue = Vec::with_capacity(pending);
    for (i, p) in places.iter().enumerate() {
        if let Place::Relative(rs) = p {
            for r in rs {
                let &j = ids
                    .get(r.id)
                    .ok_or_else(|| err(Placement, parts[i].line, "unknown placement anchor"))?;
                if matches!(places[j], Place::Relative(_)) {
                    count[i] += 1;
                    dependents[j].push(i)
                }
            }
            if count[i] == 0 {
                queue.push(i)
            }
        }
    }
    let mut extents: Vec<_> = parts.iter().map(Component::extent).collect();
    while let Some(i) = queue.pop() {
        let Place::Relative(rs) = &places[i] else {
            continue;
        };
        let line = parts[i].line;
        let mut center = Point::default();
        let own = extents[i];
        for (k, r) in rs.iter().enumerate() {
            let j = ids[r.id];
            let anchor = &parts[j];
            depth[i] = depth[i].max(depth[j] + 1);
            if depth[i] > limit {
                return Err(err(Placement, line, "placement chain too deep"));
            }
            let (ref_point, rect) = if let Some(name) = r.port {
                let p = anchor
                    .port(name)
                    .ok_or_else(|| err(Placement, line, "unknown anchor port"))?
                    .point;
                (p, Rect::at(p, 0., 0.))
            } else {
                (anchor.center, extents[j])
            };
            if k == 0 {
                center = ref_point
            }
            let offset = if let Some(name) = r.at {
                parts[i]
                    .port(name)
                    .ok_or_else(|| err(Placement, line, "unknown alignment port"))?
                    .point
            } else {
                Point::default()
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
        parts[i].center = center;
        extents[i] = own.shift(center);
        for &j in &dependents[i] {
            count[j] -= 1;
            if count[j] == 0 {
                queue.push(j)
            }
        }
    }
    if let Some(i) = count.iter().position(|&x| x != 0) {
        return Err(err(Placement, parts[i].line, "cyclic placement"));
    }
    Ok(())
}
struct Index {
    boxes: Vec<(Rect, usize)>,
    right: Vec<f64>,
    work: usize,
}
impl Index {
    fn query(
        &mut self,
        area: Rect,
        line: usize,
        mut visit: impl FnMut(Rect, usize) -> bool,
    ) -> Result<bool> {
        let start = self.right.partition_point(|&x| x <= area.l);
        for &(rect, i) in &self.boxes[start..] {
            if rect.l >= area.r {
                break;
            }
            self.work = self
                .work
                .checked_sub(1)
                .ok_or_else(|| err(Limit, line, "geometry comparison limit"))?;
            if rect.hit(area) && visit(rect, i) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
fn stub(p: Port<'_>) -> Point {
    p.point.offset(p.normal.x * 12., p.normal.y * 12.)
}
fn ortho(
    a: Port<'_>,
    b: Port<'_>,
    index: &mut Index,
    line: usize,
    bounds: Option<Rect>,
) -> Result<Vec<Point>> {
    // A nearby part may leave less than a full lead before the first turn.
    let mut lead = |pin: Port<'_>| -> Result<Point> {
        let mut end = if pin.name == "node" {
            pin.point.offset(18. * pin.normal.x, 18. * pin.normal.y)
        } else {
            stub(pin)
        };
        let mut area = Rect::at(pin.point, 0.01, 0.01);
        area.grow(Rect::at(end, 0.01, 0.01));
        index.query(area, line, |r, _| {
            if !r.contains(pin.point) {
                let x = pin.point.x.clamp(r.l, r.r);
                let y = pin.point.y.clamp(r.t, r.b);
                if (x - pin.point.x).abs() < (end.x - pin.point.x).abs() {
                    end.x = (pin.point.x + x) / 2.
                }
                if (y - pin.point.y).abs() < (end.y - pin.point.y).abs() {
                    end.y = (pin.point.y + y) / 2.
                }
            }
            false
        })?;
        Ok(end)
    };
    let (s, t) = (lead(a)?, lead(b)?);
    if (s.x == t.x && a.point.x == s.x && t.x == b.point.x)
        || (s.y == t.y && a.point.y == s.y && t.y == b.point.y)
    {
        let mut rect = Rect::at(a.point, 0.01, 0.01);
        rect.grow(Rect::at(b.point, 0.01, 0.01));
        let forward = |p: Port<'_>, q: Port<'_>| {
            (q.point.x - p.point.x) * p.normal.x + (q.point.y - p.point.y) * p.normal.y >= 0.
        };
        if forward(a, b)
            && forward(b, a)
            && !index.query(rect, line, |r, _| {
                !r.contains(a.point) && !r.contains(b.point)
            })?
        {
            return Ok(vec![a.point, b.point]);
        }
    }
    let mut paths = Vec::with_capacity(12);
    paths.push((true, (s.x + t.x) / 2.));
    paths.push((false, (s.y + t.y) / 2.));
    paths.extend([(true, s.x), (true, t.x), (false, s.y), (false, t.y)]);
    let mut p = Vec::with_capacity(6);
    let mut i = 0;
    while i < paths.len() {
        let (horizontal, v) = paths[i];
        i += 1;
        let (u, w) = if horizontal {
            (Point { x: v, y: s.y }, Point { x: v, y: t.y })
        } else {
            (Point { x: s.x, y: v }, Point { x: t.x, y: v })
        };
        p.clear();
        p.extend([a.point, s, u, w, t, b.point]);
        p.dedup();
        if bounds.is_some_and(|r| p.iter().any(|&q| !r.contains(q))) {
            continue;
        }
        let mut blocked = false;
        for segment in p.windows(2) {
            let mut area = Rect::at(segment[0], 0.01, 0.01);
            area.grow(Rect::at(segment[1], 0.01, 0.01));
            let start = segment[0] == a.point;
            let end = segment[1] == b.point;
            if index.query(area, line, |r, _| {
                if (start && r.contains(a.point)) || (end && r.contains(b.point)) {
                    return false;
                }
                if paths.len() < 64 {
                    for candidate in [
                        (true, r.l - 12.),
                        (true, r.r + 12.),
                        (false, r.t - 12.),
                        (false, r.b + 12.),
                    ] {
                        if !paths.contains(&candidate) {
                            paths.push(candidate)
                        }
                    }
                }
                true
            })? {
                blocked = true;
                break;
            }
        }
        if !blocked {
            let mut j = 1;
            while j + 1 < p.len() {
                let (a, b, c) = (p[j - 1], p[j], p[j + 1]);
                if (a.x == b.x && b.x == c.x) || (a.y == b.y && b.y == c.y) {
                    p.remove(j);
                } else {
                    j += 1
                }
            }
            return Ok(p);
        }
    }
    Err(err(Routing, line, "no unobstructed orthogonal route"))
}
pub(super) fn route(
    parts: &[Component<'_>],
    wires: &mut [Wire<'_>],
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
            return Err(err(
                Geometry,
                c.line,
                format!("{} is outside the sheet", c.id),
            ));
        }
        extent.grow(e);
        boxes.push((c.body(), i))
    }
    boxes.sort_unstable_by(|a, b| a.0.l.total_cmp(&b.0.l).then(a.1.cmp(&b.1)));
    let mut edge = f64::NEG_INFINITY;
    let right = boxes
        .iter()
        .map(|(r, _)| {
            edge = edge.max(r.r);
            edge
        })
        .collect();
    let mut index = Index {
        boxes,
        right,
        work: o.limits.work,
    };
    for (i, c) in parts.iter().enumerate() {
        if index.query(c.body(), c.line, |r, j| {
            if j >= i {
                return false;
            }
            let nested = |outer: Rect, inner: Rect| {
                outer.l < inner.l && outer.r > inner.r && outer.t < inner.t && outer.b > inner.b
            };
            !(parts[j].family == Family::Uml && nested(r, c.body())
                || c.family == Family::Uml && nested(c.body(), r))
        })? {
            return Err(err(
                Geometry,
                c.line,
                format!("{} overlaps another component", c.id),
            ));
        }
    }
    let mut cells = HashMap::<(i32, i32), Vec<(Point, usize)>>::new();
    for i in 0..wires.len() {
        let (previous, rest) = wires.split_at_mut(i);
        let w = &mut rest[0];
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
        let (mut a, mut b) = (resolve(w.from)?, resolve(w.to)?);
        if let Some(branch) = w.trunk {
            let (join, target) = if branch == Branch::Start {
                (&mut a, b.point)
            } else {
                (&mut b, a.point)
            };
            let mut best = f64::INFINITY;
            for earlier in previous {
                index.work = index
                    .work
                    .checked_sub(1)
                    .ok_or_else(|| err(Limit, w.line, "trunk comparison limit"))?;
                if earlier.net != w.net || earlier.curve == Curve::Bezier {
                    continue;
                }
                for pair in earlier.points.windows(2) {
                    let (u, v) = (pair[0], pair[1]);
                    let dx = v.x - u.x;
                    let dy = v.y - u.y;
                    let len = dx.hypot(dy);
                    if len < 20. {
                        continue;
                    }
                    let t = (((target.x - u.x) * dx + (target.y - u.y) * dy) / (len * len))
                        .clamp(10. / len, 1. - 10. / len);
                    let p = u.offset(dx * t, dy * t);
                    let distance = (p.x - target.x).abs() + (p.y - target.y).abs();
                    if distance < best {
                        best = distance;
                        join.point = p;
                        join.normal = Point::default();
                        join.name = "";
                    }
                }
            }
            if !best.is_finite() {
                return Err(err(Routing, w.line, "no usable trunk segment"));
            }
        }
        w.points = match w.curve {
            Curve::Line => vec![a.point, b.point],
            Curve::Bezier => vec![a.point, stub(a), stub(b), b.point],
            Curve::Ortho => {
                if let Some(net) = w.net.filter(|_| w.option("relation").is_none()) {
                    for p in [a.point, b.point] {
                        let x = (p.x / 10.).floor() as i32;
                        let y = (p.y / 10.).floor() as i32;
                        for i in x - 1..=x + 1 {
                            for j in y - 1..=y + 1 {
                                if let Some(near) = cells.get(&(i, j)) {
                                    for &(q, k) in near {
                                        index.work =
                                            index.work.checked_sub(1).ok_or_else(|| {
                                                err(Limit, w.line, "clearance comparison limit")
                                            })?;
                                        if k != net
                                            && (q.x - p.x).powi(2) + (q.y - p.y).powi(2) < 100.
                                        {
                                            return Err(err(
                                                Routing,
                                                w.line,
                                                "insufficient terminal clearance between nets",
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        let bucket = cells.entry((x, y)).or_default();
                        if !bucket.contains(&(p, net)) {
                            bucket.push((p, net))
                        }
                    }
                }
                ortho(a, b, &mut index, w.line, bounds)?
            }
        };
        for &p in &w.points {
            extent.grow(Rect::at(p, 0., 0.))
        }
    }
    crossings(wires, index.work, o.limits.wire_crossings)?;
    if let Some((w, h)) = o.bounds {
        return Ok(Sheet {
            x: 0.,
            y: 0.,
            width: w as f64,
            height: h as f64,
        });
    }
    let x = extent.l.floor() - 24.;
    let y = extent.t.floor() - 24.;
    Ok(Sheet {
        x,
        y,
        width: (extent.r.ceil() + 24. - x).max(64.),
        height: (extent.b.ceil() + 24. - y).max(64.),
    })
}

// Sweep by x. Sorted inputs need only a small active set on a long chain.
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
    segments.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut active = Vec::<usize>::new();
    for (idx, &(left, _, i, s, a, b)) in segments.iter().enumerate() {
        active.retain(|&k| segments[k].1 >= left);
        work = work
            .checked_sub(active.len())
            .ok_or_else(|| err(Limit, wires[i].line, "wire comparison limit"))?;
        for &other in &active {
            let (_, _, j, t, c, d) = segments[other];
            if wires[i].net == wires[j].net
                || a.y.min(b.y) > c.y.max(d.y)
                || c.y.min(d.y) > a.y.max(b.y)
            {
                continue;
            }
            if wires[i].curve == Curve::Line && wires[j].curve == Curve::Line {
                let side = |a: Point, b: Point, c: Point| {
                    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
                };
                if side(a, b, c) * side(a, b, d) <= 0. && side(c, d, a) * side(c, d, b) <= 0. {
                    return Err(err(
                        Routing,
                        wires[i.max(j)].line,
                        "separate straight wires touch or cross",
                    ));
                }
            } else if wires[i].curve == Curve::Ortho && wires[j].curve == Curve::Ortho {
                let (v, seg, p, q, r, z) = if a.x == b.x {
                    (i, s, a, b, c, d)
                } else {
                    (j, t, c, d, a, b)
                };
                if p.x != q.x
                    || r.y != z.y
                    || p.x <= r.x.min(z.x)
                    || p.x >= r.x.max(z.x)
                    || r.y < p.y.min(q.y) + 5.
                    || r.y > p.y.max(q.y) - 5.
                {
                    continue;
                }
                remaining = remaining
                    .checked_sub(1)
                    .ok_or_else(|| err(Limit, wires[v].line, "wire crossing limit"))?;
                wires[v].bridges.push((seg, Point { x: p.x, y: r.y }));
            }
        }
        active.push(idx);
    }
    for w in wires.iter_mut().filter(|w| !w.bridges.is_empty()) {
        w.bridges.sort_unstable_by(|(i, p), (j, q)| {
            i.cmp(j).then_with(|| {
                if w.points[*i].y < w.points[*i + 1].y {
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
