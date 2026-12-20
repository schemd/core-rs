use super::*;
use std::{cmp::Reverse, collections::BinaryHeap};

impl Rect {
    fn pad(self, d: f64) -> Rect {
        Rect {
            l: self.l - d,
            r: self.r + d,
            t: self.t - d,
            b: self.b + d,
        }
    }
    fn inside(self, p: Point) -> bool {
        self.l < p.x && p.x < self.r && self.t < p.y && p.y < self.b
    }
}

impl Component<'_> {
    fn obstacles(&self) -> impl Iterator<Item = Rect> + '_ {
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
        if self.kind == "junction" || p.normal == Point::default() {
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
fn span(p: Point, q: Point) -> Rect {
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
    pub previous: &'a [Wire<'b>],
    pub bounds: Option<Rect>,
    pub line: usize,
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
            if !own || self.parts[i].kind != "junction" {
                obs.push((body, 2))
            }
            if !outer.inside(s) && !outer.inside(t) {
                obs.push((outer, if own { 1 } else { 2 }))
            }
            for label in self.parts[i].obstacles() {
                if !label.inside(s) && !label.inside(t) {
                    obs.push((label, 2))
                }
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
        for p in index.boxes.iter().map(|v| v.0) {
            for r in [p, p.pad(12.)] {
                xs.extend([r.l, r.r]);
                ys.extend([r.t, r.b]);
            }
        }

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
                let mut j = 1;
                while j + 1 < path.len() {
                    if direction(path[j - 1], path[j]) == direction(path[j], path[j + 1]) {
                        path.remove(j);
                    } else {
                        j += 1
                    }
                }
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
