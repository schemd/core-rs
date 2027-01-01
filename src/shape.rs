//! Symbols that follow their terminal counts and fitted rows: gates, digital blocks and rails.
use super::*;
use math::Num as N;
use std::fmt::Write;

/// Attributes for outlines and solid marks, and the end of an empty element.
pub(crate) struct Pen {
    pub line: &'static str,
    pub solid: &'static str,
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
    /// Sized UML outlines with a single centred title. Both SVG writers
    /// use the same title baseline and font size.
    pub(crate) fn uml_box(&self, paint: &str) -> Option<(String, f64, u8)> {
        let Point { x, y } = self.half;
        let (l, t, r, b) = (N(-x), N(-y), N(x), N(y));
        let mut out = String::new();
        let (baseline, size) = match self.kind {
            "package" => {
                write!(
                    out,
                    r#"<path{paint} d="M{l} {t}H0v12H{r}V{b}H{l}ZM{l} {}H0" />"#,
                    N(12. - y)
                )
                .unwrap();
                (10., 13)
            }
            "node" | "device" | "execution" => {
                let (a, h) = (N(x - 12.), N(10. - y));
                write!(out, r#"<path{paint} d="M{l} {h}l12-10H{r}V{}l-12 10H{l}Z M{l} {h}H{a}V{b}M{a} {h}l12-10" />"#, N(y - 10.)).unwrap();
                (4., 12)
            }
            "component" | "artifact" | "partition" => {
                write!(
                    out,
                    r#"<rect{paint} x="{l}" y="{t}" width="{}" height="{}" rx="1" />"#,
                    N(x * 2.),
                    N(y * 2.)
                )
                .unwrap();
                if self.kind == "partition" {
                    write!(out, r#"<path{paint} d="M{} {t}V{b}" />"#, N(10. - x)).unwrap();
                    (4., 12)
                } else {
                    let icon = if self.kind == "component" {
                        "h14v16h-14zm-3 3h6v4h-6zm0 6h6v4h-6z"
                    } else {
                        "h9l5 5v11h-14zm9 0v5h5"
                    };
                    write!(
                        out,
                        r#"<path{paint} d="M{} {}{icon}" />"#,
                        N(x - 20.),
                        N(4. - y)
                    )
                    .unwrap();
                    (9., 12)
                }
            }
            _ => return None,
        };
        Some((out, baseline, size))
    }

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
            s.rect(pen.line, [-32., -h, 64., 2. * h], r#" rx="2""#);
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
        let pen = s.1;
        // Keep the original index so fitted controls can lie between targets.
        let mut order: Vec<_> = self
            .pins
            .iter()
            .filter(|p| p.3 == -1)
            .map(|p| f64::from(p.2) / 1000.)
            .enumerate()
            .collect();
        if let ("cnot", [(_, a), (_, b)]) = (self.kind, &order[..]) {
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
        let nc = self.count("controls");
        let control = self.option("control").unwrap_or("");
        let boxed = matches!(self.kind, "controlled" | "cphase");
        if self.fitted {
            order.sort_unstable_by(|a, b| a.1.total_cmp(&b.1));
        }
        let mut top = order[0].1;
        let mut low = top;
        write!(s.0, r#"<path{} d=""#, pen.line).unwrap();
        for (j, &(i, y)) in order.iter().enumerate() {
            let gap = if boxed {
                if i < nc { 5 } else { 7 }
            } else if self.kind == "delay" {
                12
            } else {
                0
            };
            write!(s.0, "M -42 {} H ", N(y)).unwrap();
            if gap != 0 {
                write!(s.0, "-{gap} M {gap} {} H ", N(y)).unwrap();
            }
            s.0.push_str("42");
            if boxed && j > 0 {
                write!(s.0, "M0 {}V{}", N(low), N(y - gap as f64)).unwrap();
            }
            low = if boxed { y + gap as f64 } else { y };
        }
        s.0.push('"');
        s.0.push_str(pen.end);
        if order.len() == 1 && !self.fitted {
            (top, low) = (-8., 8.);
        }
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
                if !boxed {
                    s.path(format_args!("M 0 {} V {}", N(top), N(low)));
                }
                for (i, y) in order {
                    match (kind, i < nc, control) {
                        ("swap", ..) => s.path(format_args!("M-6 {}l12 12m0-12l-12 12", N(y - 6.))),
                        (_, true, "negative") => s.circle(pen.line, 0., y, 5),
                        (_, true, "classical") => s.rect(pen.solid, [-5., y - 5., 10., 10.], ""),
                        (_, true, _) if boxed => s.circle(pen.solid, 0., y, 5),
                        ("cz", ..) | (_, true, _) => s.circle(pen.solid, 0., y, 4),
                        ("controlled" | "cphase", ..) => {
                            s.rect(pen.line, [-7., y - 7., 14., 14.], r#" rx="2""#)
                        }
                        _ => {
                            s.circle(pen.line, 0., y, 7);
                            s.path(format_args!("M0 {}v14", N(y - 7.)));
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
