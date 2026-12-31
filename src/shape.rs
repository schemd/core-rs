//! Symbols that follow their terminal counts and fitted rows: gates, digital blocks and rails.
use super::*;
use math::Num as N;
use std::fmt::Write;

/// Attributes for outlines and solid marks, and the end of an empty element.
pub(crate) struct Pen {
    pub line: &'static str,
    pub solid: &'static str,
    pub text: &'static str,
    pub end: &'static str,
}
struct Sketch<'p>(String, &'p Pen);
impl Sketch<'_> {
    fn path(&mut self, d: fmt::Arguments<'_>) {
        let p = self.1;
        write!(self.0, r#"<path{} d="{d}"{}"#, p.line, p.end).unwrap()
    }
    fn rect(&mut self, paint: &str, [x, y, w, h]: [f64; 4], extra: &str) {
        let end = self.1.end;
        write!(
            self.0,
            r#"<rect{paint} x="{}" y="{}" width="{}" height="{}"{extra}{end}"#,
            N(x),
            N(y),
            N(w),
            N(h)
        )
        .unwrap()
    }
    fn circle(&mut self, paint: &str, x: f64, y: f64, r: u8) {
        let end = self.1.end;
        write!(
            self.0,
            r#"<circle{paint} cx="{}" cy="{}" r="{r}"{end}"#,
            N(x),
            N(y)
        )
        .unwrap()
    }
}
impl Component<'_> {
    /// Symbol key and artwork, or `None` for a symbol of one fixed shape.
    pub(crate) fn shape(&self, pen: &Pen) -> Option<(String, String)> {
        let gate = self.family == Family::Digital && self.has("standard");
        if !gate && (!self.has("fit") || self.kind == "ic") {
            return None;
        }
        let mut s = Sketch(String::new(), pen);
        let key = if gate {
            self.gate(&mut s);
            String::new()
        } else {
            let rows = |side| {
                let list: Vec<_> = self
                    .offsets(side)
                    .iter()
                    .map(|&v| N(v).to_string())
                    .collect();
                format!("-{}", list.join("_"))
            };
            let mut key = if self.family == Family::Digital {
                self.digital(&mut s)
            } else {
                self.rails(&mut s)
            };
            if self.fitted {
                key += &rows(-1);
                if self.family == Family::Digital {
                    key += &rows(1)
                }
            }
            key
        };
        Some((key, s.0))
    }
    fn gate(&self, s: &mut Sketch<'_>) {
        let (kind, h, pen) = (self.kind, self.half.y, s.1);
        let iec = self.option("standard") == Some("iec");
        let (or, x) = (kind.ends_with("or"), kind.starts_with('x'));
        let bubble = if kind.starts_with('n') || kind == "xnor" {
            8.
        } else {
            0.
        };
        if iec {
            let sign = match kind {
                "and" | "nand" => "&amp;",
                "or" | "nor" => "≥1",
                "not" => "1",
                _ => "=1",
            };
            s.rect(pen.line, [-32., -h, 64., 2. * h], r#" rx="2""#);
            write!(s.0, r#"<text{} fill="currentColor" stroke="none" x="0" y="4" text-anchor="middle" font-size="14">{sign}</text>"#, pen.text).unwrap()
        } else if or {
            let hn = N(h);
            s.path(format_args!(
                "M -32 -{hn} Q 3 -{hn} 32 0 Q 3 {hn} -32 {hn} Q -12 0 -32 -{hn} Z"
            ));
            if x {
                s.path(format_args!("M -38 -{hn} Q -18 0 -38 {hn}"))
            }
        } else if kind == "not" {
            let hn = N(h);
            s.path(format_args!("M -30 -{hn} L 30 0 L -30 {hn} Z"))
        } else {
            let hn = N(h);
            s.path(format_args!(
                "M -32 -{hn} H 0 A 32 {hn} 0 0 1 0 {hn} H -32 Z"
            ))
        }
        // Where the outline meets a terminal at height `y`.
        let edge = |y: f64, side: i8| {
            let t = y / h;
            if iec {
                32. * f64::from(side)
            } else if side < 0 {
                let p = (1. - t) / 2.;
                match kind {
                    "not" => -30.,
                    _ if or => (if x { -38. } else { -32. }) + 40. * p * (1. - p),
                    _ => -32.,
                }
            } else if or {
                let p = (1. - t.abs()).sqrt();
                let q = 1. - p;
                -32. * q * q + 6. * q * p + 32. * p * p
            } else if kind == "not" {
                30. - 60. * t.abs()
            } else {
                32. * (1. - t * t).sqrt()
            }
        };
        let pins = self.pins.iter().map(|p| (f64::from(p.2) / 1000., p.3));
        if bubble > 0. {
            for (y, side) in pins.clone().filter(|p| p.1 > 0) {
                s.circle(pen.line, edge(y, side) + 4., y, 4)
            }
        }
        for (y, side) in pins {
            let x = edge(y, side);
            if side < 0 {
                s.path(format_args!("M -48 {} H {}", N(y), N(x)))
            } else {
                s.path(format_args!("M {} {} H 48", N(x + bubble), N(y)))
            }
        }
    }
    fn digital(&self, s: &mut Sketch<'_>) -> String {
        let (w, h) = (self.half.x - 16., milli(self.half.y - 16.));
        let (width, height) = (w * 2., milli(h * 2.));
        s.rect(s.1.line, [-w, -h, width, height], r#" rx="3""#);
        for p in self.pins.iter() {
            let (x, y) = (f64::from(p.1) / 1000., f64::from(p.2) / 1000.);
            if p.3 == 0 {
                s.path(format_args!(
                    "M {} {} V {}",
                    N(x),
                    N(y),
                    N(f64::from(p.4) * h)
                ))
            } else {
                s.path(format_args!(
                    "M {} {} H {}",
                    N(x),
                    N(y),
                    N(f64::from(p.3) * w)
                ))
            }
        }
        format!(
            "digital-{}-{}-{}-{}-{}-{}",
            self.kind,
            self.option("type").unwrap_or(""),
            self.count("inputs"),
            self.count("outputs"),
            N(width),
            N(height)
        )
    }
    fn rails(&self, s: &mut Sketch<'_>) -> String {
        let (rails, pen) = (self.offsets(-1), s.1);
        if let ("cnot", [a, b]) = (self.kind, &rails[..]) {
            let (an, bn) = (N(*a), N(*b));
            s.path(format_args!(
                "M -42 {an} H 42 M -42 {bn} H 42 M 0 {an} V {bn} M -7 {bn} H 7 M 0 {} V {}",
                N(b - 7.),
                N(b + 7.)
            ));
            s.circle(pen.solid, 0., *a, 4);
            s.circle(pen.line, 0., *b, 10);
            return "cnot".into();
        }
        let (mut top, mut low) = (rails[0], rails[0]);
        for &y in &rails {
            top = y.min(top);
            low = y.max(low);
            s.path(format_args!("M -42 {} H 42", N(y)))
        }
        // One rail alone still has a mark of this height.
        if rails.len() == 1 && !self.fitted {
            (top, low) = (-8., 8.)
        }
        let nc = self.count("controls");
        let control = self.option("control").unwrap_or("");
        match self.kind {
            "barrier" => write!(
                s.0,
                r#"<path{} stroke-dasharray="4 3" d="M 0 {} V {}"{}"#,
                pen.line,
                N(top - 8.),
                N(low + 8.),
                pen.end
            )
            .unwrap(),
            "delay" => s.rect(
                pen.line,
                [-12., top - 7., 24., low - top + 14.],
                r#" rx="2""#,
            ),
            kind => {
                s.path(format_args!("M 0 {} V {}", N(top), N(low)));
                for (i, &y) in rails.iter().enumerate() {
                    let near = |d: f64| (N(y - d), N(y + d));
                    match (kind, i < nc, control) {
                        ("swap", ..) => {
                            let (a, b) = near(6.);
                            s.path(format_args!("M -6 {a} L 6 {b} M 6 {a} L -6 {b}"))
                        }
                        (_, true, "negative") => s.circle(pen.line, 0., y, 5),
                        (_, true, "classical") => s.rect(pen.solid, [-5., y - 5., 10., 10.], ""),
                        ("cz", ..) | (_, true, _) => s.circle(pen.solid, 0., y, 4),
                        ("controlled" | "cphase", ..) => {
                            s.rect(pen.line, [-10., y - 10., 20., 20.], r#" rx="2""#)
                        }
                        _ => {
                            let (a, b) = near(7.);
                            s.circle(pen.line, 0., y, 10);
                            s.path(format_args!("M -7 {} H 7 M 0 {a} V {b}", N(y)))
                        }
                    }
                }
            }
        }
        format!(
            "quantum-{}-{control}-{nc}-{}-{}",
            self.kind,
            self.count("targets"),
            self.count("wires").max(1)
        )
    }
}
