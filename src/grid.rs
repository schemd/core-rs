use super::*;
use std::{cmp::Reverse, collections::BinaryHeap};

impl Rect {
    pub(super) fn pad(self, d: f64) -> Rect {
        Rect {
            l: self.l - d,
            r: self.r + d,
            t: self.t - d,
            b: self.b + d,
        }
    }
    pub(super) fn inside(self, p: Point) -> bool {
        self.l < p.x && p.x < self.r && self.t < p.y && p.y < self.b
    }
}

impl Component<'_> {
    pub(super) fn obstacles(&self) -> impl Iterator<Item = Rect> + '_ {
        self.text()
            .into_iter()
            .filter(|l| !l.text.is_empty())
            .map(|l| {
                let w = milli(text_width(l.text, 12., false) * 0.5);
                let x = l.x
                    + match l.anchor {
                        "start" => w,
                        "end" => -w,
                        _ => 0.,
                    };
                Rect::at(self.center.offset(x, l.y - 3.5), w + 8., 12.5)
            })
    }
    pub(super) fn escape(&self, p: Port<'_>, bounds: Option<Rect>) -> Point {
        if self.meets() || p.normal == Point::default() {
            return p.point;
        }
        let r = self.body().pad(12.);
        if p.normal.x != 0. {
            return Point {
                x: if p.normal.x < 0. { r.l } else { r.r },
                y: p.point.y,
            };
        }
        let mut q = Point {
            x: p.point.x,
            y: if p.normal.y < 0. { r.t } else { r.b },
        };
        let orig = q;
        for l in self.obstacles() {
            if q.x > l.l && q.x < l.r {
                if p.normal.y < 0. && l.t < q.y && l.b > q.y - 12. {
                    q.y = l.t
                }
                if p.normal.y > 0. && l.b > q.y && l.t < q.y + 12. {
                    q.y = l.b
                }
            }
        }
        if bounds.is_some_and(|r| !r.contains(q)) {
            orig
        } else {
            q
        }
    }
}

fn axis(mut v: Vec<f64>, low: f64, high: f64, gap: f64) -> Vec<f64> {
    v.sort_unstable_by(f64::total_cmp);
    v.dedup();
    let mut out = Vec::new();
    let mut last = low;
    for x in v
        .into_iter()
        .filter(|&x| x >= low && x <= high)
        .chain([high])
    {
        let mut n = (last / 12.).ceil() * 12.;
        while n <= x {
            if n > last + gap && n < x - gap {
                n = ((x - gap) / 12.).ceil() * 12.;
                continue;
            }
            if n >= last + 6. && n <= x - 6. {
                out.push(n)
            }
            n += 12.
        }
        if out.last() != Some(&x) {
            out.push(x)
        }
        last = x
    }
    out
}
pub(super) fn span(p: Point, q: Point) -> Rect {
    Rect {
        l: p.x.min(q.x),
        r: p.x.max(q.x),
        t: p.y.min(q.y),
        b: p.y.max(q.y),
    }
}
fn direction(p: Point, q: Point) -> usize {
    if p.x != q.x {
        1
    } else if p.y != q.y {
        2
    } else {
        0
    }
}
fn straighten(path: &mut Vec<Point>) {
    let mut j = 1;
    while j + 1 < path.len() {
        if direction(path[j - 1], path[j]) == direction(path[j], path[j + 1]) {
            path.remove(j);
        } else {
            j += 1
        }
    }
}
fn estimate(p: Point, t: Point, d: usize, end: usize, face: f64) -> i64 {
    let (x, y) = (p.x - t.x, p.y - t.y);
    if x == 0. && y == 0. {
        return 0;
    }
    let (ahead, aside) = if end == 1 {
        (x * face, y)
    } else {
        (y * face, x)
    };
    let along = d == end;
    let bends = if end == 0 {
        i64::from(match d {
            1 => y != 0.,
            2 => x != 0.,
            _ => x != 0. && y != 0.,
        })
    } else if aside == 0. {
        if ahead > 0. {
            i64::from(!along && d != 0)
        } else {
            3 + i64::from(along)
        }
    } else if ahead >= 0. {
        1 + i64::from(along)
    } else {
        2 + i64::from(d != 0 && !along)
    };
    ((x.abs() + y.abs()) * 1000.).round() as i64 + 100000 * bends
}
pub(super) struct Grid<'a, 'b> {
    pub parts: &'a [Component<'b>],
    pub branch: Option<Branch>,
    pub leads: &'a [(Option<usize>, Point, Point)],
    pub fixed: &'a [(Option<usize>, Point, Point)],
    /// Net, wire and centre for each end at a test point with a marker 12 units long.
    pub far: &'a [(Option<usize>, usize, Point)],
    pub previous: &'a [Wire<'b>],
    pub bounds: Option<Rect>,
    pub line: usize,
    pub wire: usize,
    pub marked: bool,
    pub owners: [usize; 2],
    pub net: Option<usize>,
}

fn segments_intersect(a: Point, b: Point, c: Point, d: Point) -> bool {
    if a.x.max(b.x) < c.x.min(d.x)
        || c.x.max(d.x) < a.x.min(b.x)
        || a.y.max(b.y) < c.y.min(d.y)
        || c.y.max(d.y) < a.y.min(b.y)
    {
        return false;
    }
    let cross =
        |o: Point, p: Point, q: Point| (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
    let d1 = cross(a, b, c);
    let d2 = cross(a, b, d);
    let d3 = cross(c, d, a);
    let d4 = cross(c, d, b);
    if ((d1 > 0. && d2 < 0.) || (d1 < 0. && d2 > 0.))
        && ((d3 > 0. && d4 < 0.) || (d3 < 0. && d4 > 0.))
    {
        return true;
    }
    let on_seg = |p: Point, q: Point, r: Point| {
        r.x >= p.x.min(q.x) && r.x <= p.x.max(q.x) && r.y >= p.y.min(q.y) && r.y <= p.y.max(q.y)
    };
    (d1 == 0. && on_seg(a, b, c))
        || (d2 == 0. && on_seg(a, b, d))
        || (d3 == 0. && on_seg(c, d, a))
        || (d4 == 0. && on_seg(c, d, b))
}
impl Grid<'_, '_> {
    /// The runs that its net has already, and whether their wire has a marker.
    pub fn runs(&self) -> impl Iterator<Item = (bool, Rect)> + '_ {
        self.previous
            .iter()
            .filter(|w| w.curve == Curve::Ortho && w.net == self.net)
            .flat_map(|w| {
                let marked = w.markers() != ("none", "none");
                w.points.windows(2).map(move |p| (marked, span(p[0], p[1])))
            })
    }
    /// The shortest way from `a` to `b` along the wires that its net has already.
    pub fn follow(&self, a: Point, b: Point, index: &mut Index) -> Result<Option<Vec<Point>>> {
        let runs: Vec<_> = self.runs().map(|(_, run)| run).collect();
        let mut nodes: Vec<_> = runs
            .iter()
            .flat_map(|r| [Point { x: r.l, y: r.t }, Point { x: r.r, y: r.b }])
            .chain([a, b])
            .collect();
        // Two runs of the net are also joined where they cross.
        for h in runs.iter().filter(|r| r.t == r.b) {
            for v in runs.iter().filter(|r| r.l == r.r) {
                let p = Point { x: v.l, y: h.t };
                if h.contains(p) && v.contains(p) {
                    nodes.push(p)
                }
            }
        }
        nodes.sort_unstable_by(|p, q| p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y)));
        nodes.dedup();
        let mut left: Vec<_> = nodes.iter().map(|&p| (p, f64::INFINITY, p)).collect();
        for n in &mut left {
            if n.0 == b {
                n.1 = 0.
            }
        }
        // From `b` to `a`, so the parents read in the order of the wire.
        let mut parent = HashMap::new();
        while let Some(at) = (0..left.len())
            .filter(|&i| left[i].1.is_finite())
            .min_by(|&i, &j| {
                let (p, q) = (left[i], left[j]);
                let place = p.0.x.total_cmp(&q.0.x).then(p.0.y.total_cmp(&q.0.y));
                p.1.total_cmp(&q.1).then(place)
            })
        {
            index.work = index
                .work
                .checked_sub(left.len() * runs.len())
                .ok_or_else(|| err(Limit, self.line, "routing work limit"))?;
            let (p, cost, to) = left.swap_remove(at);
            parent.insert((p.x.to_bits(), p.y.to_bits()), to);
            if p == a {
                let mut path = vec![a];
                while let Some(&next) = path
                    .last()
                    .and_then(|p| parent.get(&(p.x.to_bits(), p.y.to_bits())))
                    .filter(|next| Some(*next) != path.last())
                {
                    path.push(next)
                }
                straighten(&mut path);
                return Ok(Some(path));
            }
            for n in &mut left {
                let next = cost + (p.x - n.0.x).abs() + (p.y - n.0.y).abs();
                if next < n.1 && runs.iter().any(|r| r.contains(p) && r.contains(n.0)) {
                    (n.1, n.2) = (next, p)
                }
            }
        }
        Ok(None)
    }
    pub fn path(
        &self,
        a: Point,
        s: Point,
        t: Point,
        b: Point,
        index: &mut Index,
    ) -> Result<Vec<Point>> {
        let tree = self.branch.is_some();
        let dir = if tree { 0 } else { direction(a, s) };
        let end = direction(b, t);
        let face = ((t.x - b.x) + (t.y - b.y)).signum();
        let mut same = Vec::new();
        let mut win = Rect {
            l: s.x.min(t.x),
            r: s.x.max(t.x),
            t: s.y.min(t.y),
            b: s.y.max(t.y),
        }
        .pad(96.);
        for w in self
            .previous
            .iter()
            .filter(|w| w.curve == Curve::Ortho && w.net == self.net)
        {
            for pair in w.points.windows(2) {
                let (p, q) = (pair[0], pair[1]);
                if tree {
                    win.grow(Rect::at(p, 96., 96.));
                    win.grow(Rect::at(q, 96., 96.))
                }
                same.push(span(p, q));
            }
        }
        let r = self.bounds.unwrap_or(win);
        let mut xs = vec![s.x, t.x, a.x, b.x, r.l, r.r];
        let mut ys = vec![s.y, t.y, a.y, b.y, r.t, r.b];
        let mut obs = Vec::new();
        index.query(win.pad(12.), self.line, |body, i| {
            let outer = body.pad(12.);
            let own = self.owners.contains(&i);
            for z in [body, outer] {
                xs.extend([z.l, z.r]);
                ys.extend([z.t, z.b]);
            }
            if !own || !self.parts[i].meets() {
                obs.push((body, 2))
            } else if self.parts[i].kind == "testpoint" {
                // Its net enters the circle along the two lines through the centre alone.
                let c = self.parts[i].center;
                for x in [body.l, body.r] {
                    for y in [body.t, body.b] {
                        obs.push((span(c, Point { x, y }), 2))
                    }
                }
            }
            if !outer.inside(s) && !outer.inside(t) {
                obs.push((outer, if own { 1 } else { 2 }))
            }
            if self.parts[i].kind != "testpoint" {
                for label in self.parts[i].obstacles() {
                    if !label.inside(s) && !label.inside(t) {
                        obs.push((label, 2))
                    }
                }
            }
            false
        })?;
        index
            .labels
            .query(win.pad(12.), self.line, &mut index.work, |label, _| {
                if !label.inside(s) && !label.inside(t) {
                    obs.push((label, 2))
                }
                false
            })?;
        let mut copper = Vec::new();
        let mut pins = Vec::new();
        let mut avoid = Vec::new();
        for &(net, u, v) in self.leads {
            xs.extend([u.x, v.x]);
            ys.extend([u.y, v.y]);
            if net == self.net {
                pins.push(u);
                if u != v {
                    avoid.push((span(u, v), v))
                }
            } else {
                copper.push((u, v))
            }
        }
        for p in index.bodies.boxes.iter().map(|v| v.0) {
            for r in [p, p.pad(12.)] {
                xs.extend([r.l, r.r]);
                ys.extend([r.t, r.b]);
            }
        }

        let far: Vec<_> = self
            .far
            .iter()
            .filter(|(net, ..)| *net == self.net)
            .map(|&(_, wire, p)| (p, wire == self.wire))
            .collect();
        for &(p, own) in &far {
            if own {
                xs.extend([p.x - 13., p.x + 13.]);
                ys.extend([p.y - 13., p.y + 13.]);
            }
        }
        // The price of a turn there on top of its bend. The marker needs the run at it to be longer than 12 units, so the
        // wire that carries it has no turn closer. The others of the net avoid one, and leave that side to it.
        let shut = |q: Point| {
            far.iter()
                .filter(|(p, _)| (p.x - q.x).abs() + (p.y - q.y).abs() < 12.0005)
                .try_fold(0, |sum, &(_, own)| (!own).then_some(sum + 200000))
        };

        let limit = || err(Limit, self.line, "routing work limit");
        for w in self.previous {
            index.work = index.work.checked_sub(w.points.len()).ok_or_else(limit)?;
            if w.curve != Curve::Ortho || w.net == self.net {
                continue;
            }
            for pair in w.points.windows(2) {
                let (p, q) = (pair[0], pair[1]);
                xs.extend([p.x, q.x]);
                ys.extend([p.y, q.y]);
                copper.push((p, q));
            }
            if let Some(l) = w.label_rect() {
                if !l.inside(s) && !l.inside(t) {
                    obs.push((l, 2))
                }
            }
        }
        let gap = (self.leads.len() / 2 + 4) as f64 * 12.;
        let xs = axis(
            xs,
            win.l.max(r.l).min(s.x.min(t.x)),
            win.r.min(r.r).max(s.x.max(t.x)),
            gap,
        );
        let ys = axis(
            ys,
            win.t.max(r.t).min(s.y.min(t.y)),
            win.b.min(r.b).max(s.y.max(t.y)),
            gap,
        );
        let width = xs.len();
        let n = width
            .checked_mul(ys.len())
            .filter(|&x| x <= 1_000_000)
            .ok_or_else(limit)?;
        index.work = index.work.checked_sub(n).ok_or_else(limit)?;
        let cell =
            |p: Point| ys.partition_point(|&y| y < p.y) * width + xs.partition_point(|&x| x < p.x);
        let pt = |i: usize| Point {
            x: xs[i % width],
            y: ys[i / width],
        };
        let start = cell(s) * 4 + dir;
        let goal = cell(t);
        let mut dist = vec![(i64::MAX, usize::MAX); n * 4];
        let mut queue = BinaryHeap::new();
        if tree {
            index.work = index
                .work
                .checked_sub(n.saturating_mul(same.len() + pins.len()))
                .ok_or_else(limit)?;
            for i in 0..n {
                let q = pt(i);
                let degree = same
                    .iter()
                    .filter(|r| r.contains(q))
                    .map(|r| {
                        usize::from(q.x > r.l || q.y > r.t) + usize::from(q.x < r.r || q.y < r.b)
                    })
                    .sum::<usize>();
                if (1..3).contains(&degree)
                    && !pins
                        .iter()
                        .any(|p| (q.x - p.x).abs() + (q.y - p.y).abs() < 24.)
                    && !avoid.iter().any(|(r, _)| r.contains(q))
                {
                    dist[i * 4] = (0, usize::MAX);
                    queue.push((Reverse(estimate(q, t, 0, end, face)), 0, Reverse(i * 4)))
                }
            }
        } else {
            dist[start] = (0, usize::MAX);
            queue.push((Reverse(0), 0, Reverse(start)));
        }
        while let Some((_, g, Reverse(state))) = queue.pop() {
            let (cost, prev) = dist[state];
            if cost != g {
                continue;
            }
            let i = state / 4;
            let d = state % 4;
            let p = pt(i);
            if i == goal {
                let mut path = vec![b, t];
                let mut j = state;
                while dist[j].1 != usize::MAX {
                    let k = dist[j].1;
                    if k % 4 != j % 4 {
                        path.push(pt(k / 4))
                    }
                    j = k
                }
                if tree {
                    path.push(pt(j / 4))
                } else {
                    path.extend([s, a]);
                }
                path.reverse();
                path.dedup();
                straighten(&mut path);
                return Ok(path);
            }
            'step: for (edge, next) in [
                (i % width > 0, i.wrapping_sub(1)),
                (i % width + 1 < width, i + 1),
                (i >= width, i.wrapping_sub(width)),
                (i + width < n, i + width),
            ] {
                if !edge || next == prev / 4 {
                    continue;
                }
                let q = pt(next);
                if avoid
                    .iter()
                    .any(|(r, v)| r.contains(q) && (q != *v || (*v != s && *v != t)))
                {
                    continue;
                }
                let nd = direction(p, q);
                let st = next * 4 + nd;
                let bend =
                    i64::from(d != 0 && d != nd) + i64::from(next == goal && end != 0 && end != nd);
                let len = (((q.x - p.x).abs() + (q.y - p.y).abs()) * 1000.).round() as i64;
                let mut cost = g + len + 100000 * bend;
                if d != 0 && d != nd {
                    let Some(price) = shut(p) else { continue };
                    cost += price
                }
                if next == goal && end != 0 && end != nd {
                    let Some(price) = shut(q) else { continue };
                    cost += price
                }
                if cost >= dist[st].0 {
                    continue;
                }
                let seg = Rect {
                    l: p.x.min(q.x),
                    r: p.x.max(q.x),
                    t: p.y.min(q.y),
                    b: p.y.max(q.y),
                };
                index.work = index
                    .work
                    .checked_sub(obs.len() + copper.len() + 1)
                    .ok_or_else(limit)?;
                let mut soft = false;
                for &(rect, mode) in &obs {
                    if rect.hit(seg) {
                        if mode == 2 {
                            continue 'step;
                        }
                        soft = true
                    }
                }
                for &z in &same {
                    if z.contains(p) && z.contains(q) {
                        continue 'step;
                    }
                    if z.contains(q) && next != goal {
                        cost += 2000000
                    }
                }
                if soft {
                    cost += len
                }
                for &(u, v) in &copper {
                    let line = Rect {
                        l: u.x.min(v.x),
                        r: u.x.max(v.x),
                        t: u.y.min(v.y),
                        b: u.y.max(v.y),
                    };
                    if line.contains(q)
                        && (nd == direction(u, v) || u == q || v == q || next == goal)
                        || line.contains(p) && nd != d
                    {
                        continue 'step;
                    }
                }
                for &(net, u, v) in self.fixed {
                    if net != self.net && segments_intersect(p, q, u, v) {
                        continue 'step;
                    }
                }
                if cost < dist[st].0 {
                    dist[st] = (cost, state);
                    queue.push((
                        Reverse(cost + estimate(q, t, nd, end, face)),
                        cost,
                        Reverse(st),
                    ))
                }
            }
        }
        Err(err(Routing, self.line, "no unobstructed orthogonal route")
            .with_subcode(Subcode::WireNoRoute)
            .with_hint("increase component spacing or orient ports to face each other"))
    }
}
