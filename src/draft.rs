use super::*;
use layout::{Place, Rect};

const ORIGIN: f64 = 80.;
const BLOCK: usize = 32;
#[derive(Default)]
struct Placed {
    parts: Vec<(usize, Rect)>,
    bounds: Vec<Rect>,
}
fn beside(
    a: &Component<'_>,
    b: &Component<'_>,
    from: &str,
    to: &str,
    down: &Placed,
    anchor: usize,
    work: &mut usize,
) -> Result<Option<Point>> {
    let fixed = a
        .port(from)
        .ok_or_else(|| err(Reference, a.line, "missing anchor pin"))?;
    let own = b
        .port(to)
        .ok_or_else(|| err(Reference, b.line, "missing draft pin"))?;
    let z = Point::default();
    let outward = if fixed.point == a.center {
        z
    } else {
        fixed.normal
    };
    let mut d = if own.point == z {
        z
    } else {
        Point {
            x: -own.normal.x,
            y: -own.normal.y,
        }
    };
    if d == z || d.x * outward.x + d.y * outward.y < 0. {
        d = if outward == z {
            Point { x: 1., y: 0. }
        } else {
            outward
        }
    }
    let shape = b.rectangle().pad(30.);
    let mut distance = 100.;
    for _ in 0..8 {
        for _ in 0..=20 {
            let base = fixed
                .point
                .offset(d.x * distance - own.point.x, d.y * distance - own.point.y);
            let mut farther = false;
            for step in 0..=120 {
                let offset = if step % 2 == 0 {
                    -10. * step as f64
                } else {
                    10. * (step + 1) as f64
                };
                let p = if d.x == 0. {
                    base.offset(offset, 0.)
                } else {
                    base.offset(0., offset)
                };
                let r = shape.shift(p);
                let mut hit = false;
                let mut charge = |n| -> Result<()> {
                    *work = work
                        .checked_sub(n)
                        .ok_or_else(|| err(Limit, b.line, "draft comparison limit"))?;
                    Ok(())
                };
                'scan: for (block, bounds) in down.parts.chunks(BLOCK).zip(&down.bounds).rev() {
                    if !r.hit(*bounds) {
                        charge(block.len())?;
                        continue;
                    }
                    for &(j, q) in block.iter().rev() {
                        charge(1)?;
                        if r.hit(q) {
                            hit = true;
                            if j != anchor {
                                farther = false;
                                break 'scan;
                            }
                            farther = step == 0
                        }
                    }
                }
                if !hit {
                    return Ok(Some(p));
                }
                if farther {
                    break;
                }
            }
            if !farther {
                break;
            }
            distance += 20.;
        }
        distance += 80.;
    }
    Ok(None)
}
pub(super) fn apply(
    parts: &mut [Component<'_>],
    places: &[Place<'_>],
    wires: &[Wire<'_>],
    mut work: usize,
) -> Result<()> {
    let mut edges = vec![vec![]; parts.len()];
    for w in wires {
        edges[w.from.component].push((w.from, w.to, true));
        edges[w.to.component].push((w.to, w.from, false))
    }
    let mut open: Vec<_> = places.iter().map(|p| matches!(p, Place::Draft)).collect();
    let mut queue = vec![];
    let mut down = Placed::default();
    let mut all: Option<Rect> = None;
    let mut row: Option<Rect> = None;
    let mut seed = 0;
    let mut next = 0;
    let mut behind = 0;
    let whole = open.iter().all(|&v| v);
    for (i, p) in places.iter().enumerate() {
        if let Place::At(pt) = p {
            parts[i].center = *pt;
            queue.push(i)
        }
    }
    let mut settled = 0;
    loop {
        for &i in &queue[settled..] {
            let r = parts[i].rectangle();
            if down.parts.len() % BLOCK == 0 {
                down.bounds.push(r);
            } else {
                down.bounds.last_mut().unwrap().grow(r);
            }
            down.parts.push((i, r));
            all.get_or_insert(r).grow(r);
            row.get_or_insert(r).grow(r)
        }
        settled = queue.len();
        let mut link = None;
        while next < queue.len() {
            let i = queue[next];
            if let Some(&(a, b, _)) = edges[i].iter().find(|(_, b, f)| *f && open[b.component]) {
                link = Some((a, b));
                break;
            }
            next += 1
        }
        while link.is_none() && behind < queue.len() {
            let i = queue[behind];
            if let Some(&(a, b, _)) = edges[i].iter().find(|(_, b, _)| open[b.component]) {
                link = Some((a, b));
                break;
            }
            behind += 1
        }
        let (i, at) = if let Some((a, b)) = link {
            (
                b.component,
                beside(
                    &parts[a.component],
                    &parts[b.component],
                    a.port,
                    b.port,
                    &down,
                    a.component,
                    &mut work,
                )?,
            )
        } else {
            while seed < open.len() && !open[seed] {
                seed += 1
            }
            if seed == open.len() {
                break;
            }
            (seed, None)
        };
        let p = at.unwrap_or_else(|| {
            let own = parts[i].rectangle();
            match (all, row) {
                (Some(a), Some(r)) if r.r - a.l < 960. => Point {
                    x: r.r + 60. - own.l,
                    y: r.t - own.t,
                },
                (Some(a), _) => {
                    row = None;
                    Point {
                        x: a.l - own.l,
                        y: a.b + 60. - own.t,
                    }
                }
                _ => Point {
                    x: ORIGIN - own.l,
                    y: ORIGIN - own.t,
                },
            }
        });
        parts[i].center = Point {
            x: milli(p.x),
            y: milli(p.y),
        };
        open[i] = false;
        queue.push(i)
    }
    if whole {
        if let Some(r) = all {
            for c in parts {
                c.center = c.center.offset(ORIGIN - r.l.floor(), ORIGIN - r.t.floor())
            }
        }
    }
    Ok(())
}
