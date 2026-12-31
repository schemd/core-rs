//! Balanced k-d tree for wire contacts and symbol spacing. A query only narrows
//! the candidates. Callers retain their original distance and tolerance tests.
pub(crate) struct Index(Vec<([f64; 2], usize)>);

const LEAF: usize = 16;

impl Index {
    pub fn new(points: impl Iterator<Item = [f64; 2]>) -> Self {
        fn split(points: &mut [([f64; 2], usize)], axis: usize) {
            if points.len() > LEAF {
                let mid = points.len() / 2;
                points.select_nth_unstable_by(mid, |a, b| a.0[axis].total_cmp(&b.0[axis]));
                let (left, right) = points.split_at_mut(mid);
                split(left, 1 - axis);
                split(&mut right[1..], 1 - axis);
            }
        }
        let mut tree = Self(points.enumerate().map(|(i, p)| (p, i)).collect());
        split(&mut tree.0, 0);
        tree
    }

    pub fn visit(&self, lo: [f64; 2], hi: [f64; 2], mut visit: impl FnMut(usize)) {
        fn query(
            points: &[([f64; 2], usize)],
            axis: usize,
            lo: [f64; 2],
            hi: [f64; 2],
            visit: &mut dyn FnMut(usize),
        ) {
            if points.len() <= LEAF {
                for &([x, y], i) in points {
                    if x >= lo[0] && x <= hi[0] && y >= lo[1] && y <= hi[1] {
                        visit(i);
                    }
                }
                return;
            }
            let (left, right) = points.split_at(points.len() / 2);
            let (p, i) = right[0];
            if lo[axis] <= p[axis] {
                query(left, 1 - axis, lo, hi, visit);
            }
            if hi[axis] >= p[axis] {
                if lo[axis] <= p[axis] && lo[1 - axis] <= p[1 - axis] && hi[1 - axis] >= p[1 - axis]
                {
                    visit(i);
                }
                query(&right[1..], 1 - axis, lo, hi, visit);
            }
        }
        query(&self.0, 0, lo, hi, &mut visit);
    }
}

#[test]
fn inclusive_ranges_match_full_scan_with_repeated_coordinates() {
    let points: Vec<_> = (0..513)
        .map(|i| [f64::from(i % 17 - 8), f64::from(i % 11 - 5)])
        .collect();
    let tree = Index::new(points.iter().copied());
    for &[x, y] in &points[..187] {
        for (w, h) in [(0., 0.), (0., 3.), (5., 0.), (2.5, 1.5), (20., 20.)] {
            let mut hits = vec![0; points.len()];
            tree.visit([x - w, y - h], [x + w, y + h], |i| hits[i] += 1);
            for (i, &[u, v]) in points.iter().enumerate() {
                assert_eq!(hits[i], i32::from((u - x).abs() <= w && (v - y).abs() <= h));
            }
        }
    }
}
