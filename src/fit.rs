//! Fit pins to incoming wires, resolving leftmost parts first.
use super::*;
use std::collections::HashMap;

fn interpolate(values: &[Option<f64>], pitch: f64) -> Vec<f64> {
    let Some(first) = values.iter().position(Option::is_some) else {
        return vec![];
    };
    let mut last = first;
    let mut next = first;
    (0..values.len())
        .map(|i| {
            if let Some(y) = values[i] {
                last = i;
                return y;
            }
            if i < first {
                return values[first].unwrap() - (first - i) as f64 * pitch;
            }
            if next < i {
                next = (i..values.len())
                    .find(|&j| values[j].is_some())
                    .unwrap_or(values.len())
            }
            let base = values[last].unwrap();
            if next == values.len() {
                return base + (i - last) as f64 * pitch;
            }
            base + milli((values[next].unwrap() - base) * (i - last) as f64 / (next - last) as f64)
        })
        .collect()
}
pub(super) fn apply(parts: &mut [Component<'_>], wires: &[Wire<'_>]) -> Result<()> {
    let mut order: Vec<_> = parts
        .iter()
        .enumerate()
        .filter_map(|(i, c)| get(&c.attrs, "fit").map(|_| i))
        .collect();
    if order.is_empty() {
        return Ok(());
    }
    order.sort_unstable_by(|&a, &b| {
        let (a, b) = (&parts[a], &parts[b]);
        a.center
            .x
            .total_cmp(&b.center.x)
            .then(a.center.y.total_cmp(&b.center.y))
            .then(a.id.cmp(b.id))
    });
    let mut waiting = vec![false; parts.len()];
    for &i in &order {
        waiting[i] = true
    }
    let mut links = HashMap::new();
    for w in wires {
        for (a, b) in [(w.from, w.to), (w.to, w.from)] {
            if waiting[a.component] && a.component != b.component {
                links
                    .entry((a.component, a.port))
                    .or_insert_with(Vec::new)
                    .push(b)
            }
        }
    }
    for i in order {
        waiting[i] = false;
        let c = &parts[i];
        let arrival = |p: &Pin<'_>| -> Option<f64> {
            links
                .get(&(i, p.0))?
                .iter()
                .filter(|t| !waiting[t.component])
                .filter_map(|t| {
                    let a = parts[t.component].port(t.port)?.point;
                    Some(((a.x - c.center.x).abs(), a.y))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
                .map(|p| p.1)
        };
        let rails = c.family == Family::Quantum;
        let pitch = if rails || c.kind == "ic" { 18. } else { 16. };
        let [mut left, mut right] = [-1, 1].map(|nx| {
            c.pins
                .iter()
                .filter(|p| p.3 == nx)
                .map(arrival)
                .collect::<Vec<_>>()
        });
        if rails {
            for (a, b) in left.iter_mut().zip(&right) {
                *a = a.or(*b)
            }
            right.clone_from(&left)
        }
        let rows = [interpolate(&left, pitch), interpolate(&right, pitch)];
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        for side in &rows {
            let mut ordered = side.clone();
            if rails {
                ordered.sort_by(f64::total_cmp)
            }
            if ordered.windows(2).any(|p| p[1] - p[0] < 16.) {
                return Err(err(
                    Geometry,
                    c.line,
                    "fitted pins need 16 units of separation",
                ));
            }
            if let (Some(a), Some(b)) = (ordered.first(), ordered.last()) {
                low = low.min(*a);
                high = high.max(*b)
            }
        }
        if low > high {
            continue;
        }
        let c = &mut parts[i];
        c.fitted = true;
        c.center.y = milli((low + high) / 2.);
        let reach = (high - c.center.y).max(c.center.y - low);
        c.half.y = milli(match (rails, c.kind) {
            (_, "cnot") => reach + 15.,
            (true, _) => 24f64.max(reach + 14.),
            _ => c.half.y.max(reach + pitch + 16.),
        });
        let half = (c.half.y * 1000.).round() as i32;
        let mut indices = [0; 3];
        for pin in c.pins.to_mut() {
            let side = match pin.3 {
                -1 => 0,
                1 => 1,
                _ => 2,
            };
            let idx = indices[side];
            indices[side] += 1;
            if side == 2 && !rails {
                pin.2 = i32::from(pin.4) * half;
                continue;
            }
            let side = if rails { 0 } else { side };
            let n = if side == 0 { left.len() } else { right.len() };
            pin.2 = rows[side].get(idx).map_or_else(
                || component::distributed(idx, n, 2 * half - 32000),
                |&v| ((v - c.center.y) * 1000.).round() as i32,
            );
        }
        if rails {
            c.aim()
        }
    }
    Ok(())
}
