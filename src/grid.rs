use super::*;
use std::{cmp::Reverse, collections::BinaryHeap};

const AVOID_RAW: u16 = 1;
const AVOID: u16 = 2;
const BH_HARD: u16 = 4;
const BH_SOFT: u16 = 8;
const BV_HARD: u16 = 16;
const BV_SOFT: u16 = 32;
const CU_ANY: u16 = 64;
const CU_H: u16 = 128;
const CU_V: u16 = 256;
const CU_END: u16 = 512;

#[derive(Default)]
pub(super) struct RouterScratch {
    ready: bool,
    axes: [Vec<f64>; 2],
    raw: [Vec<f64>; 2],
    xs: Vec<f64>,
    ys: Vec<f64>,
    dx: Vec<i64>,
    dy: Vec<i64>,
    obs: Vec<(Rect, u8)>,
    same: Vec<Rect>,
    copper: Vec<(Point, Point)>,
    pins: Vec<Point>,
    avoid: Vec<(Rect, Point)>,
    far: Vec<(Point, bool)>,
    flags: Vec<u16>,
    same_cnt: Vec<u16>,
    deg: Vec<u8>,
    tree_cells: Vec<u32>,
    g_cost: Vec<i64>,
    prev: Vec<u32>,
    stamp: Vec<u32>,
    epoch: u32,
    queue: BinaryHeap<(Reverse<i64>, i64, Reverse<u32>)>,
}

fn rng(a: &[f64], lo: f64, hi: f64, open: bool) -> std::ops::Range<usize> {
    if open {
        a.partition_point(|&v| v <= lo)..a.partition_point(|&v| v < hi)
    } else {
        a.partition_point(|&v| v < lo)..a.partition_point(|&v| v <= hi)
    }
}
fn edge_rng(a: &[f64], lo: f64, hi: f64) -> std::ops::Range<usize> {
    let r = rng(a, lo, hi, true);
    if r.start >= a.len() {
        0..0
    } else {
        r.start.saturating_sub(1)..r.end.min(a.len() - 1)
    }
}

impl Rect {
    pub(crate) fn pad(self, d: f64) -> Rect {
        Rect {
            l: self.l - d,
            r: self.r + d,
            t: self.t - d,
            b: self.b + d,
        }
    }
    pub(crate) fn inside(self, p: Point) -> bool {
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

fn axis(v: &mut Vec<f64>, out: &mut Vec<f64>, low: f64, high: f64, gap: f64) {
    math::sort_f64(v);
    v.dedup();
    out.clear();
    let mut last = low;
    for x in v
        .iter()
        .copied()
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
    pub far: &'a [(Option<usize>, usize, Point)],
    pub previous: &'a [Wire<'b>],
    pub bounds: Option<Rect>,
    pub line: usize,
    pub wire: usize,
    pub marked: bool,
    pub owners: [usize; 2],
    pub net: Option<usize>,
}

fn cross(o: Point, p: Point, q: Point) -> f64 {
    (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x)
}
fn segments_intersect(a: Point, b: Point, c: Point, d: Point) -> bool {
    let (u, v) = (span(a, b), span(c, d));
    if u.r < v.l || v.r < u.l || u.b < v.t || v.b < u.t {
        return false;
    }
    let (d1, d2, d3, d4) = (
        cross(a, b, c),
        cross(a, b, d),
        cross(c, d, a),
        cross(c, d, b),
    );
    (d1 * d2 < 0. && d3 * d4 < 0.)
        || (d1 == 0. && u.contains(c))
        || (d2 == 0. && u.contains(d))
        || (d3 == 0. && v.contains(a))
        || (d4 == 0. && v.contains(b))
}
impl Grid<'_, '_> {
    pub fn runs(&self) -> impl Iterator<Item = (bool, Rect)> + '_ {
        self.previous
            .iter()
            .filter(|w| w.curve == Curve::Ortho && w.net == self.net)
            .flat_map(|w| {
                let m = w.markers() != ("none", "none");
                w.points.windows(2).map(move |p| (m, span(p[0], p[1])))
            })
    }
    pub fn follow(&self, a: Point, b: Point, index: &mut Index) -> Result<Option<Vec<Point>>> {
        let runs: Vec<_> = self.runs().map(|(_, r)| r).collect();
        let mut nodes: Vec<_> = runs
            .iter()
            .flat_map(|r| [Point { x: r.l, y: r.t }, Point { x: r.r, y: r.b }])
            .chain([a, b])
            .collect();
        for h in runs.iter().filter(|r| r.t == r.b) {
            for v in runs.iter().filter(|r| r.l == r.r) {
                let p = Point { x: v.l, y: h.t };
                if h.contains(p) && v.contains(p) {
                    nodes.push(p)
                }
            }
        }
        math::sort_slice(&mut nodes, |p, q| {
            p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y))
        });
        nodes.dedup();
        let n = nodes.len();
        let (mut dist, mut parent, mut done, mut rem) = (
            vec![f64::INFINITY; n],
            vec![usize::MAX; n],
            vec![false; n],
            n,
        );
        if let Some(bi) = nodes.iter().position(|&p| p == b) {
            (dist[bi], parent[bi]) = (0., bi);
        }
        while let Some(at) = (0..n)
            .filter(|&i| !done[i] && dist[i].is_finite())
            .min_by(|&i, &j| dist[i].total_cmp(&dist[j]).then(i.cmp(&j)))
        {
            index.work = index
                .work
                .checked_sub(rem * runs.len())
                .ok_or_else(|| err(Limit, self.line, "routing work limit"))?;
            done[at] = true;
            rem -= 1;
            let (p, cost) = (nodes[at], dist[at]);
            if p == a {
                let (mut path, mut cur) = (vec![a], at);
                while parent[cur] != usize::MAX && parent[cur] != cur {
                    cur = parent[cur];
                    path.push(nodes[cur]);
                }
                straighten(&mut path);
                return Ok(Some(path));
            }
            for j in 0..n {
                if !done[j] {
                    let q = nodes[j];
                    let next = cost + (p.x - q.x).abs() + (p.y - q.y).abs();
                    if next < dist[j] && runs.iter().any(|r| r.contains(p) && r.contains(q)) {
                        (dist[j], parent[j]) = (next, at);
                    }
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
        sc: &mut RouterScratch,
    ) -> Result<Vec<Point>> {
        let RouterScratch {
            ready,
            axes,
            raw,
            xs,
            ys,
            dx,
            dy,
            obs,
            same,
            copper,
            pins,
            avoid,
            far,
            flags,
            same_cnt,
            deg,
            tree_cells,
            g_cost,
            prev,
            stamp,
            epoch,
            queue,
        } = sc;
        if !*ready {
            *ready = true;
            for &(p, _) in &index.bodies.boxes {
                axes[0].extend([p.l - 12., p.l, p.r, p.r + 12.]);
                axes[1].extend([p.t - 12., p.t, p.b, p.b + 12.]);
            }
            for &(_, u, v) in self.leads {
                axes[0].extend([u.x, v.x]);
                axes[1].extend([u.y, v.y]);
            }
            for v in axes.iter_mut() {
                math::sort_f64(v);
                v.dedup();
            }
        }
        let (tree, end, face) = (
            self.branch.is_some(),
            direction(b, t),
            ((t.x - b.x) + (t.y - b.y)).signum(),
        );
        let dir = if tree { 0 } else { direction(a, s) };
        same.clear();
        let mut win = span(s, t).pad(96.);
        for w in self
            .previous
            .iter()
            .filter(|w| w.curve == Curve::Ortho && w.net == self.net)
        {
            for p in w.points.windows(2) {
                if tree {
                    win.grow(Rect::at(p[0], 96., 96.));
                    win.grow(Rect::at(p[1], 96., 96.));
                }
                same.push(span(p[0], p[1]));
            }
        }
        let r = self.bounds.unwrap_or(win);
        let (x_lo, x_hi, y_lo, y_hi) = (
            win.l.max(r.l).min(s.x.min(t.x)),
            win.r.min(r.r).max(s.x.max(t.x)),
            win.t.max(r.t).min(s.y.min(t.y)),
            win.b.min(r.b).max(s.y.max(t.y)),
        );
        let gr = Rect {
            l: x_lo,
            r: x_hi,
            t: y_lo,
            b: y_hi,
        };
        let in_win = |sr: Rect| sr.r >= x_lo && sr.l <= x_hi && sr.b >= y_lo && sr.t <= y_hi;
        raw[0].clear();
        raw[1].clear();
        raw[0].extend([s.x, t.x, a.x, b.x, r.l, r.r]);
        raw[1].extend([s.y, t.y, a.y, b.y, r.t, r.b]);
        raw[0].extend_from_slice(&axes[0][rng(&axes[0], x_lo, x_hi, false)]);
        raw[1].extend_from_slice(&axes[1][rng(&axes[1], y_lo, y_hi, false)]);
        obs.clear();
        index.query(win.pad(12.), self.line, |body, i| {
            let (outer, own) = (body.pad(12.), self.owners.contains(&i));
            if !own || !self.parts[i].meets() {
                obs.push((body, 2))
            } else if self.parts[i].kind == "testpoint" {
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
                for l in self.parts[i].obstacles() {
                    if !l.inside(s) && !l.inside(t) {
                        obs.push((l, 2))
                    }
                }
            }
            false
        })?;
        index
            .labels
            .query(win.pad(12.), self.line, &mut index.work, &mut |l, _| {
                if !l.inside(s) && !l.inside(t) {
                    obs.push((l, 2))
                }
                false
            })?;
        copper.clear();
        pins.clear();
        avoid.clear();
        for &(net, u, v) in self.leads {
            let sr = span(u, v);
            if net == self.net {
                if tree
                    && u.x >= x_lo - 24.
                    && u.x <= x_hi + 24.
                    && u.y >= y_lo - 24.
                    && u.y <= y_hi + 24.
                {
                    pins.push(u);
                }
                if u != v && in_win(sr) {
                    avoid.push((sr, v));
                }
            } else if in_win(sr) {
                copper.push((u, v));
            }
        }
        far.clear();
        for &(net, wire, p) in self.far {
            if net == self.net {
                let own = wire == self.wire;
                far.push((p, own));
                if own {
                    raw[0].extend([p.x - 13., p.x + 13.]);
                    raw[1].extend([p.y - 13., p.y + 13.]);
                }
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
                for x in [p.x, q.x] {
                    if x >= x_lo && x <= x_hi {
                        raw[0].push(x);
                    }
                }
                for y in [p.y, q.y] {
                    if y >= y_lo && y <= y_hi {
                        raw[1].push(y);
                    }
                }
                if in_win(span(p, q)) {
                    copper.push((p, q));
                }
            }
            if let Some(l) = w
                .label_rect()
                .filter(|l| l.hit(gr) && !l.inside(s) && !l.inside(t))
            {
                obs.push((l, 2))
            }
        }
        let gap = (self.leads.len() / 2 + 4) as f64 * 12.;
        axis(&mut raw[0], xs, x_lo, x_hi, gap);
        axis(&mut raw[1], ys, y_lo, y_hi, gap);
        let (width, height) = (xs.len(), ys.len());
        let n = width
            .checked_mul(height)
            .filter(|&x| x <= 1_000_000)
            .ok_or_else(limit)?;
        index.work = index.work.checked_sub(n).ok_or_else(limit)?;
        dx.clear();
        dx.extend(
            xs.windows(2)
                .map(|p| ((p[1] - p[0]) * 1000.).round() as i64),
        );
        dy.clear();
        dy.extend(
            ys.windows(2)
                .map(|p| ((p[1] - p[0]) * 1000.).round() as i64),
        );
        for &idx in tree_cells.iter() {
            deg[idx as usize] = 0;
        }
        tree_cells.clear();
        flags.clear();
        flags.resize(n, 0);
        if !same.is_empty() {
            same_cnt.clear();
            same_cnt.resize(n, 0);
        }
        if tree && deg.len() < n {
            deg.resize(n, 0);
        }
        // Marking a cell is much cheaper than a step of the search, so eight of them cost one unit.
        let work = &mut index.work;
        let mut charge = |cells: usize| -> Result<()> {
            *work = work.checked_sub(cells / 8 + 1).ok_or_else(limit)?;
            Ok(())
        };
        for &(rect, mode) in obs.iter() {
            let (hb, vb) = if mode == 2 {
                (BH_HARD, BV_HARD)
            } else {
                (BH_SOFT, BV_SOFT)
            };
            for (xr, yr, bit) in [
                (
                    edge_rng(xs, rect.l, rect.r),
                    rng(ys, rect.t, rect.b, true),
                    hb,
                ),
                (
                    rng(xs, rect.l, rect.r, true),
                    edge_rng(ys, rect.t, rect.b),
                    vb,
                ),
            ] {
                charge(xr.len() * yr.len())?;
                for ry in yr {
                    for rx in xr.clone() {
                        flags[ry * width + rx] |= bit;
                    }
                }
            }
        }
        for &(r, v) in avoid.iter() {
            let (xr, yr, ex) = (
                rng(xs, r.l, r.r, false),
                rng(ys, r.t, r.b, false),
                v == s || v == t,
            );
            charge(xr.len() * yr.len())?;
            for ry in yr {
                for rx in xr.clone() {
                    flags[ry * width + rx] |= AVOID_RAW
                        | if !ex || xs[rx] != v.x || ys[ry] != v.y {
                            AVOID
                        } else {
                            0
                        };
                }
            }
        }
        for &z in same.iter() {
            let (xr, yr) = (rng(xs, z.l, z.r, false), rng(ys, z.t, z.b, false));
            charge(xr.len() * yr.len())?;
            for ry in yr.clone() {
                for rx in xr.clone() {
                    let idx = ry * width + rx;
                    flags[idx] |= if rx + 1 < xr.end { BH_HARD } else { 0 }
                        | if ry + 1 < yr.end { BV_HARD } else { 0 };
                    same_cnt[idx] = same_cnt[idx].saturating_add(1);
                    if tree {
                        let add = u8::from(xs[rx] > z.l || ys[ry] > z.t)
                            + u8::from(xs[rx] < z.r || ys[ry] < z.b);
                        if add > 0 {
                            if deg[idx] == 0 {
                                tree_cells.push(idx as u32);
                            }
                            deg[idx] = deg[idx].saturating_add(add);
                        }
                    }
                }
            }
        }
        for &(u, v) in copper.iter() {
            let line = span(u, v);
            let (xr, yr) = (
                rng(xs, line.l, line.r, false),
                rng(ys, line.t, line.b, false),
            );
            charge(xr.len() * yr.len())?;
            let db = match direction(u, v) {
                1 => CU_ANY | CU_H,
                2 => CU_ANY | CU_V,
                _ => CU_ANY,
            };
            for ry in yr {
                for rx in xr.clone() {
                    let (x, y) = (xs[rx], ys[ry]);
                    flags[ry * width + rx] |= db
                        | if (x == u.x && y == u.y) || (x == v.x && y == v.y) {
                            CU_END
                        } else {
                            0
                        };
                }
            }
        }
        // Straight and curved wires of other nets close the grid edges that they touch.
        charge(self.fixed.len())?;
        for &(net, u, v) in self.fixed {
            if net == self.net || !in_win(span(u, v)) {
                continue;
            }
            let turn = |p: Point| Point { x: p.y, y: p.x };
            for (a, b, u, v, bit) in [
                (&*xs, &*ys, u, v, BH_HARD),
                (&*ys, &*xs, turn(u), turn(v), BV_HARD),
            ] {
                let line = span(u, v);
                for j in rng(b, line.t, line.b, false) {
                    let y = b[j];
                    // The segment meets a line across it at one point, so on at most two edges.
                    let edges = if u.y == v.y {
                        edge_rng(a, line.l - 1., line.r + 1.)
                    } else {
                        let k =
                            a.partition_point(|&x| cross(u, v, Point { x, y }) * (v.y - u.y) > 0.);
                        k.saturating_sub(1)..(k + 1).min(a.len() - 1)
                    };
                    charge(edges.len())?;
                    for i in edges {
                        if segments_intersect(Point { x: a[i], y }, Point { x: a[i + 1], y }, u, v)
                        {
                            let at = if bit == BH_HARD {
                                j * width + i
                            } else {
                                i * width + j
                            };
                            flags[at] |= bit;
                        }
                    }
                }
            }
        }
        let cell =
            |p: Point| ys.partition_point(|&y| y < p.y) * width + xs.partition_point(|&x| x < p.x);
        let pt = |i: usize| Point {
            x: xs[i % width],
            y: ys[i / width],
        };
        let (start, goal, states) = (cell(s) * 4 + dir, cell(t), n * 4);
        if stamp.len() < states {
            stamp.resize(states, 0);
            g_cost.resize(states, 0);
            prev.resize(states, u32::MAX);
        }
        *epoch = epoch.wrapping_add(1);
        if *epoch == 0 {
            stamp.fill(0);
            *epoch = 1;
        }
        let ep = *epoch;
        queue.clear();
        if tree {
            charge(tree_cells.len().saturating_mul(pins.len()))?;
            for &idx_u32 in tree_cells.iter() {
                let i = idx_u32 as usize;
                if (1..3).contains(&deg[i]) && (flags[i] & AVOID_RAW) == 0 {
                    let q = pt(i);
                    if !pins
                        .iter()
                        .any(|p| (q.x - p.x).abs() + (q.y - p.y).abs() < 24.)
                    {
                        let st = i * 4;
                        (stamp[st], g_cost[st], prev[st]) = (ep, 0, u32::MAX);
                        queue.push((Reverse(estimate(q, t, 0, end, face)), 0, Reverse(st as u32)));
                    }
                }
            }
        } else {
            (stamp[start], g_cost[start], prev[start]) = (ep, 0, u32::MAX);
            queue.push((Reverse(0), 0, Reverse(start as u32)));
        }
        let (has_same, has_far) = (!same.is_empty(), !far.is_empty());
        let shut = |q: Point| {
            far.iter()
                .filter(|(p, _)| (p.x - q.x).abs() + (p.y - q.y).abs() < 12.0005)
                .try_fold(0i64, |sum, &(_, own)| (!own).then_some(sum + 200000))
        };
        while let Some((_, g, Reverse(state_u32))) = queue.pop() {
            let state = state_u32 as usize;
            if stamp[state] != ep || g_cost[state] != g {
                continue;
            }
            let (pv, i, d) = (prev[state], state / 4, state % 4);
            if i == goal {
                let (mut path, mut j) = (vec![b, t], state);
                while prev[j] != u32::MAX {
                    let k = prev[j] as usize;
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
            index.work = index.work.checked_sub(1).ok_or_else(limit)?;
            let (rx, ry, p_cu, prev_cell) = (
                i % width,
                i / width,
                (flags[i] & CU_ANY) != 0,
                (pv / 4) as usize,
            );
            let p = Point {
                x: xs[rx],
                y: ys[ry],
            };
            for step in 0..4u8 {
                let (next, ec, nx, ny, len) = match step {
                    0 if rx > 0 => (i - 1, i - 1, rx - 1, ry, dx[rx - 1]),
                    1 if rx + 1 < width => (i + 1, i, rx + 1, ry, dx[rx]),
                    2 if ry > 0 => (i - width, i - width, rx, ry - 1, dy[ry - 1]),
                    3 if ry + 1 < height => (i + width, i, rx, ry + 1, dy[ry]),
                    _ => continue,
                };
                let (nd, hard, soft, cu_dir) = if step < 2 {
                    (1, BH_HARD, BH_SOFT, CU_H)
                } else {
                    (2, BV_HARD, BV_SOFT, CU_V)
                };
                if next == prev_cell || (p_cu && nd != d) {
                    continue;
                }
                let (ef, nf) = (flags[ec], flags[next]);
                if (ef & hard) != 0
                    || (nf
                        & (AVOID
                            | if next == goal {
                                CU_ANY
                            } else {
                                CU_END | cu_dir
                            }))
                        != 0
                {
                    continue;
                }
                let (th, tg) = (d != 0 && d != nd, next == goal && end != 0 && end != nd);
                let mut cost = g
                    + len
                    + 100000 * (i64::from(th) + i64::from(tg))
                    + if (ef & soft) != 0 { len } else { 0 };
                if has_same && next != goal {
                    cost += 2000000 * i64::from(same_cnt[next]);
                }
                let q = Point {
                    x: xs[nx],
                    y: ys[ny],
                };
                if has_far {
                    if th {
                        let Some(pr) = shut(p) else { continue };
                        cost += pr;
                    }
                    if tg {
                        let Some(pr) = shut(q) else { continue };
                        cost += pr;
                    }
                }
                let st = next * 4 + nd;
                if stamp[st] == ep && cost >= g_cost[st] {
                    continue;
                }
                (stamp[st], g_cost[st], prev[st]) = (ep, cost, state_u32);
                queue.push((
                    Reverse(cost + estimate(q, t, nd, end, face)),
                    cost,
                    Reverse(st as u32),
                ));
            }
        }
        Err(err(Routing, self.line, "no unobstructed orthogonal route")
            .with_subcode(Subcode::WireNoRoute)
            .with_hint("increase component spacing or orient ports to face each other"))
    }
}
