use std::collections::{BTreeMap, HashMap};

use crate::parse::ParsedSchematic;

/// Quantized sheet coordinate in units of `0.01 mm`.
pub(crate) type GridPt = (i64, i64);

pub(crate) fn quantize(x: f64, y: f64) -> GridPt {
    ((x * 100.0).round() as i64, (y * 100.0).round() as i64)
}

/// Extracted electrical net in a KiCad schematic.
#[derive(Debug, Clone)]
pub(crate) struct KicadNet {
    /// Human-readable name from a label or power symbol, if any.
    pub name: Option<String>,
    /// Whether this net is connected to a ground power symbol (`GND`, `Earth`, etc.).
    pub is_ground: bool,
    /// Power rail name if connected to a non-ground power symbol (e.g. `VCC`, `+5V`).
    pub power_rail: Option<String>,
    /// Connected `(symbol_index, pin_index)` terminals (excluding power symbols).
    pub terminals: Vec<(usize, usize)>,
}

pub(crate) fn extract_nets(sch: &ParsedSchematic) -> Vec<KicadNet> {
    let mut pt_ids: HashMap<GridPt, usize> = HashMap::new();
    let mut points: Vec<GridPt> = Vec::new();
    let mut intern = |pt: GridPt| -> usize {
        if let Some(&id) = pt_ids.get(&pt) {
            id
        } else {
            let id = points.len();
            points.push(pt);
            pt_ids.insert(pt, id);
            id
        }
    };

    // Intern all wire endpoints, junctions, labels, and symbol pins.
    let mut wire_pairs: Vec<(usize, usize, GridPt, GridPt)> = Vec::with_capacity(sch.wires.len());
    for w in &sch.wires {
        let p1 = quantize(w.x1, w.y1);
        let p2 = quantize(w.x2, w.y2);
        let i1 = intern(p1);
        let i2 = intern(p2);
        wire_pairs.push((i1, i2, p1, p2));
    }
    for &(jx, jy) in &sch.junctions {
        intern(quantize(jx, jy));
    }
    let mut label_pts: Vec<(usize, &str)> = Vec::with_capacity(sch.labels.len());
    for lbl in &sch.labels {
        let id = intern(quantize(lbl.x, lbl.y));
        label_pts.push((id, lbl.name.as_str()));
    }
    let mut pin_pts: Vec<(usize, usize, usize)> = Vec::new();
    for (si, sym) in sch.symbols.iter().enumerate() {
        for (pi, pin) in sym.pins.iter().enumerate() {
            let id = intern(quantize(pin.sheet_x, pin.sheet_y));
            pin_pts.push((si, pi, id));
        }
    }

    let mut dsu = Dsu::new(points.len());

    // 1. Connect endpoints of every wire segment.
    for &(i1, i2, _, _) in &wire_pairs {
        dsu.union(i1, i2);
    }

    // 2. Connect any contact point (endpoint, junction, pin, label) lying on a wire segment.
    for (pt_idx, &pt) in points.iter().enumerate() {
        for &(i1, _i2, a, b) in &wire_pairs {
            if pt != a && pt != b && point_on_segment(pt, a, b) {
                dsu.union(pt_idx, i1);
            }
        }
    }

    // 3. Unite all labels sharing the same name (case-sensitive in KiCad, except power names).
    let mut label_first: HashMap<&str, usize> = HashMap::new();
    for &(pt_idx, name) in &label_pts {
        if let Some(&first) = label_first.get(name) {
            dsu.union(first, pt_idx);
        } else {
            label_first.insert(name, pt_idx);
        }
    }

    // 4. Unite all power symbols sharing the same canonical power net name.
    let mut power_first: HashMap<String, usize> = HashMap::new();
    let mut power_roots: Vec<(usize, String, bool)> = Vec::new();
    for &(si, _pi, pt_idx) in &pin_pts {
        let sym = &sch.symbols[si];
        if !sym.is_power {
            continue;
        }
        let raw_name = if !sym.value.is_empty() {
            sym.value.as_str()
        } else {
            sym.lib_id.split(':').next_back().unwrap_or("PWR")
        };
        let is_gnd = is_ground_name(raw_name) || is_ground_name(&sym.lib_id);
        let key = if is_gnd {
            "GND".to_owned()
        } else {
            raw_name.trim().to_owned()
        };
        if let Some(&first) = power_first.get(&key) {
            dsu.union(first, pt_idx);
        } else {
            power_first.insert(key.clone(), pt_idx);
        }
        power_roots.push((pt_idx, key, is_gnd));
    }

    // 5. Group non-power symbol pins, labels, and power metadata by DSU root.
    let mut groups: BTreeMap<usize, KicadNet> = BTreeMap::new();
    for &(si, pi, pt_idx) in &pin_pts {
        if sch.symbols[si].is_power {
            continue;
        }
        let r = dsu.find(pt_idx);
        groups
            .entry(r)
            .or_insert_with(|| KicadNet {
                name: None,
                is_ground: false,
                power_rail: None,
                terminals: Vec::new(),
            })
            .terminals
            .push((si, pi));
    }
    for &(pt_idx, name) in &label_pts {
        let r = dsu.find(pt_idx);
        if let Some(net) = groups.get_mut(&r) {
            if net.name.is_none() {
                net.name = Some(name.to_owned());
            }
        }
    }
    for (pt_idx, key, is_gnd) in power_roots {
        let r = dsu.find(pt_idx);
        if let Some(net) = groups.get_mut(&r) {
            if is_gnd {
                net.is_ground = true;
                if net.name.is_none() {
                    net.name = Some("GND".to_owned());
                }
            } else {
                if net.power_rail.is_none() {
                    net.power_rail = Some(key.clone());
                }
                if net.name.is_none() {
                    net.name = Some(key);
                }
            }
        }
    }

    groups.into_values().collect()
}

pub(crate) fn is_ground_name(raw: &str) -> bool {
    let tail = raw.split(':').next_back().unwrap_or(raw).trim();
    let upper = tail.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "GND" | "GNDA" | "GNDD" | "GNDREF" | "GNDPWR" | "EARTH" | "CHASSIS" | "0V" | "COM"
    ) || upper.starts_with("GND_")
        || upper.ends_with("_GND")
}

/// Exact integer point-on-segment test on the `0.01 mm` grid (with <= 0.02 mm tolerance
/// for rotated/diagonal wires).
fn point_on_segment(p: GridPt, a: GridPt, b: GridPt) -> bool {
    let min_x = a.0.min(b.0) - 1;
    let max_x = a.0.max(b.0) + 1;
    let min_y = a.1.min(b.1) - 1;
    let max_y = a.1.max(b.1) + 1;
    if p.0 < min_x || p.0 > max_x || p.1 < min_y || p.1 > max_y {
        return false;
    }
    let dx = (b.0 - a.0) as i128;
    let dy = (b.1 - a.1) as i128;
    let px = (p.0 - a.0) as i128;
    let py = (p.1 - a.1) as i128;
    let cross = (dx * py - dy * px).abs();
    let len_sq = dx * dx + dy * dy;
    if len_sq == 0 {
        return false;
    }
    // Perpendicular distance <= 1 grid unit (0.01 mm): cross^2 <= len_sq.
    cross * cross <= len_sq
}

struct Dsu {
    parent: Vec<usize>,
}

impl Dsu {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[ra.max(rb)] = ra.min(rb);
        }
    }
}
