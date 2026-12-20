use super::*;
use generated::{CONTROL_PINS, IN_PINS, OUT_PINS, TARGET_PINS};

fn distributed(i: usize, n: usize, span: f64) -> i32 {
    (((i + 1) as f64 / (n + 1) as f64 - 0.5) * span * 1000.).round() as i32
}
fn valid(rule: Rule, v: &str) -> bool {
    match rule {
        Rule::Enum(values) => values.contains(&v),
        Rule::Text(min, max) => (min..=max).contains(&v.encode_utf16().count()),
        Rule::Range(min, max, int) => {
            let n = if int {
                v.parse::<u16>().ok().map(f64::from)
            } else {
                parse::decimal(v)
            };
            n.is_some_and(|n| n >= min as f64 && n <= max as f64)
        }
        Rule::Pins(max) => v.trim().is_empty() || v.split(',').take(max + 1).count() <= max,
        Rule::Rows(max, len) => {
            v.trim().is_empty()
                || (v.split(';').count() <= max
                    && v.split(';')
                        .map(str::trim)
                        .all(|r| !r.is_empty() && r.encode_utf16().count() <= len))
        }
    }
}
impl<'a> Component<'a> {
    pub(crate) fn new(
        s: Schema,
        id: &'a str,
        label: &'a str,
        line: usize,
        color: &'a str,
        mut attrs: Attrs<'a>,
        options: Options<'a>,
    ) -> Result<Self> {
        let kind = s.kind;
        for &(k, v) in &attrs {
            if !s.options.iter().any(|&(key, r, _)| key == k && valid(r, v)) {
                return Err(err(
                    Code::Option,
                    line,
                    format!("invalid {kind} option {k}"),
                ));
            }
        }
        if get(&attrs, "fit").is_some() && get(&attrs, "orientation").is_some() {
            return Err(err(Code::Option, line, "fit conflicts with orientation"));
        }
        let ty = get(&attrs, "type");
        if options.standard == Standard::Iec
            && s.options.iter().any(|r| r.0 == "standard")
            && get(&attrs, "standard").is_none()
            && !(kind == "inductor" && matches!(ty, Some("transformer" | "coupled")))
        {
            attrs.push(("standard", "iec"))
        }
        let turn = match get(&attrs, "orientation") {
            Some("down") => 1,
            Some("left") => 2,
            Some("up") => 3,
            _ => 0,
        };
        let mut c = Self {
            kind,
            id,
            label,
            line,
            color,
            attrs,
            turn,
            defaults: s.options,
            variant: s.start,
            center: Point::default(),
            family: s.family,
            pins: Cow::Borrowed(&[]),
            half: Point::default(),
            labels: options.labels,
        };
        c.variant = (s.start..s.end)
            .find(|&i| {
                VARIANTS[i]
                    .when
                    .iter()
                    .all(|&(k, v)| c.option(k) == Some(v))
            })
            .ok_or_else(|| {
                err(
                    Code::Option,
                    line,
                    "unsupported combination of component options",
                )
            })?;
        let shape = &VARIANTS[c.variant];
        c.pins = Cow::Borrowed(shape.pins);
        c.half = Point {
            x: shape.size.0 as f64 / 1000.,
            y: shape.size.1 as f64 / 1000.,
        };
        c.adapt()?;
        Ok(c)
    }
    /// Effective value, including part and sheet defaults.
    pub fn option(&self, k: &str) -> Option<&'a str> {
        if let Some(v) = get(&self.attrs, k) {
            return Some(v);
        }
        match (get(&self.attrs, "type"), k) {
            (Some("demux"), "inputs") | (Some("joiner"), "outputs") => Some("1"),
            (Some("demux"), "outputs") => Some("2"),
            (Some("full"), "inputs") => Some("3"),
            (_, "labels") if self.family != Family::Uml => Some(match self.labels {
                Labels::Both => "both",
                Labels::None => "none",
                Labels::Id => "id",
                Labels::Value => "value",
            }),
            _ => self
                .defaults
                .iter()
                .find(|a| a.0 == k && !a.2.is_empty())
                .map(|a| a.2),
        }
    }
    pub(crate) fn count(&self, k: &str) -> usize {
        self.option(k).and_then(|s| s.parse().ok()).unwrap_or(0)
    }
    pub(crate) fn details(&self) -> impl Iterator<Item = &'a str> + '_ {
        ["parameter", "phase", "matrix"]
            .into_iter()
            .filter_map(|k| get(&self.attrs, k))
            .filter(|s| !s.is_empty())
    }
    fn adapt(&mut self) -> Result<()> {
        if self.family == Family::Quantum && self.details().next().is_some() {
            let width = self
                .details()
                .map(|s| s.chars().count() as f64 * 6.)
                .fold(16., f64::max);
            self.half = Point {
                x: (width + 20.).clamp(50., 104.) / 2. + 23.,
                y: 25. + self.details().count() as f64 * 7.5,
            };
            for p in self.pins.to_mut() {
                p.1 = p.3 as i32 * (self.half.x * 1000.) as i32
            }
            return Ok(());
        }
        if self.kind == "ic" {
            return self.ic();
        }
        if self.family == Family::Uml {
            let mut resize = false;
            for (key, axis) in [("width", &mut self.half.x), ("height", &mut self.half.y)] {
                if let Some(v) = get(&self.attrs, key).and_then(parse::decimal) {
                    *axis = v / 2.;
                    resize = true
                }
            }
            let rows = ["attributes", "operations", "details"]
                .map(|k| self.option(k).map_or(0, |r| r.split(';').count()));
            if rows.iter().sum::<usize>() > 0 {
                self.half.y += rows.iter().sum::<usize>() as f64 * 9.;
                resize = true
            }
            if resize {
                for pin in self.pins.to_mut() {
                    pin.1 = (pin.3 as f64 * self.half.x * 1000.) as i32;
                    pin.2 = (pin.4 as f64 * self.half.y * 1000.) as i32
                }
            }
            return Ok(());
        }
        if self.family == Family::Digital
            && self
                .attrs
                .iter()
                .any(|a| matches!(a.0, "inputs" | "outputs"))
            && !matches!(
                self.kind,
                "flipflop" | "comparator" | "logic" | "clock" | "buffer"
            )
        {
            let (ni, no) = (self.count("inputs"), self.count("outputs"));
            let gate = self.option("standard").is_some();
            let h = if gate {
                48.max(ni.max(no) * 16)
            } else {
                52.max(ni.max(no) * 16 + 20)
            } as f64;
            self.half.y = h / 2. + if gate { 0. } else { 16. };
            let mut pins = Vec::with_capacity(ni + no + 3);
            for (n, names, side) in [(ni, IN_PINS, -1), (no, OUT_PINS, 1)] {
                let mut side_names = &names[..n];
                if self.kind == "bus" {
                    side_names = match (self.option("type"), side) {
                        (Some("tap"), 1) => &["tap"],
                        (Some("joiner"), 1) => &["bus"],
                        (Some("joiner"), _) => side_names,
                        (_, -1) => &["bus"],
                        _ => side_names,
                    };
                }
                for (i, &name) in side_names.iter().enumerate() {
                    let name = if self.kind == "register" && i == 0 {
                        if side < 0 { "in" } else { "out" }
                    } else {
                        name
                    };
                    pins.push(Pin(
                        name,
                        (self.half.x * 1000.) as i32 * side,
                        distributed(i, side_names.len(), h),
                        side as i8,
                        0,
                    ))
                }
            }
            pins.extend(self.pins.iter().copied().filter(|p| p.4 != 0).map(|mut p| {
                p.2 = p.4 as i32 * (self.half.y * 1000.) as i32;
                p
            }));
            self.pins = Cow::Owned(pins);
        }
        if self.family == Family::Quantum
            && self
                .attrs
                .iter()
                .any(|a| matches!(a.0, "targets" | "controls" | "wires"))
        {
            let (nc, nt) = (self.count("controls"), self.count("targets"));
            let tracks = (nc + nt).max(self.count("wires"));
            let mut pins = Vec::with_capacity(3 * tracks);
            let y = |i: usize| (2 * i as i32 + 1 - tracks as i32) * 9000;
            for (names, nx) in [(IN_PINS, -1), (OUT_PINS, 1)] {
                for (i, &name) in names[..tracks].iter().enumerate() {
                    pins.push(Pin(name, nx * 42000, y(i), nx as i8, 0))
                }
            }
            for (i, &name) in CONTROL_PINS[..nc].iter().enumerate() {
                pins.push(Pin(name, 0, y(i), 0, -1))
            }
            for (i, &name) in TARGET_PINS[..nt].iter().enumerate() {
                pins.push(Pin(name, 0, y(nc + i), 0, 1))
            }
            self.half.y = 24f64.max(9. * tracks as f64 + 6.);
            self.pins = Cow::Owned(pins);
        }
        Ok(())
    }
    fn ic(&mut self) -> Result<()> {
        let sides = ["left", "right", "top", "bottom"].map(|s| self.option(s).unwrap_or("").trim());
        let sizes = sides.map(|s| {
            if s.is_empty() {
                0
            } else {
                s.split(',').count()
            }
        });
        let w = 88.max(sizes[2].max(sizes[3]) * 22 + 24) as f64;
        let h = 64.max(sizes[0].max(sizes[1]) * 18 + 24) as f64;
        self.half = Point {
            x: w / 2. + 16.,
            y: h / 2. + 16.,
        };
        let mut pins = Vec::<Pin>::with_capacity(sizes.iter().sum());
        for (side, raw) in sides.iter().enumerate() {
            if raw.is_empty() {
                continue;
            }
            let sign = if side % 2 == 0 { -1 } else { 1 };
            for (i, name) in raw.split(',').map(str::trim).enumerate() {
                if !parse::ident(name, false)
                    || name.len() > 64
                    || matches!(name, "in" | "out")
                    || pins.iter().any(|p| p.0 == name)
                {
                    return Err(err(Code::Option, self.line, "invalid or duplicate IC pin"));
                }
                pins.push(if side < 2 {
                    Pin(
                        name,
                        (self.half.x * 1000.) as i32 * sign,
                        distributed(i, sizes[side], h),
                        sign as i8,
                        0,
                    )
                } else {
                    Pin(
                        name,
                        distributed(i, sizes[side], w),
                        (self.half.y * 1000.) as i32 * sign,
                        0,
                        sign as i8,
                    )
                })
            }
        }
        if pins.is_empty() {
            return Err(err(Code::Option, self.line, "IC needs at least one pin"));
        }
        self.pins = Cow::Owned(pins);
        Ok(())
    }
    fn place(&self, p: Pin<'a>) -> Port<'a> {
        let pt = Point {
            x: p.1 as f64 / 1000.,
            y: p.2 as f64 / 1000.,
        }
        .rotate(self.turn);
        Port {
            name: p.0,
            point: pt.offset(self.center.x, self.center.y),
            normal: Point {
                x: p.3 as f64,
                y: p.4 as f64,
            }
            .rotate(self.turn),
        }
    }
    pub fn ports(&self) -> impl ExactSizeIterator<Item = Port<'a>> + '_ {
        self.pins.iter().map(|&pin| self.place(pin))
    }
    /// Resolve a canonical pin, alias or lifeline offset, in sheet coordinates.
    pub fn port<'s>(&self, name: &'s str) -> Option<Port<'s>>
    where
        'a: 's,
    {
        let variant = &VARIANTS[self.variant];
        let lookup = |n: &str| self.pins.iter().find(|p| p.0 == n);
        if let Some(p) = lookup(name) {
            return Some(self.place(*p));
        }
        if self.kind == "ic" {
            let (first, sign) = match name {
                "in" => ("in1", -1),
                "out" => ("out1", 1),
                _ => return None,
            };
            return lookup(first)
                .or_else(|| self.pins.iter().find(|p| p.3 == sign || p.4 == sign))
                .map(|p| self.place(*p));
        }
        if self.kind == "lifeline" {
            for side in ["left", "right"] {
                if let Some(off) = name.strip_prefix(side).and_then(|n| n.parse::<u32>().ok()) {
                    if off as f64 > self.half.y * 2. {
                        return None;
                    }
                    let mut p = self.place(*lookup(side)?);
                    let y = off as f64 - self.half.y;
                    if y != 0. {
                        p.name = name;
                        p.point.y += y
                    }
                    return Some(p);
                }
            }
        }
        if let Some(&canon) = get(variant.aliases, name).as_ref() {
            return lookup(canon).map(|p| self.place(*p));
        }
        variant
            .extra
            .iter()
            .find(|p| p.0 == name)
            .map(|p| self.place(*p))
    }
    pub(crate) fn width(&self, p: &str) -> usize {
        match (self.kind, p) {
            ("port" | "classical-register", _) | ("register", "in" | "out") | ("bus", "bus") => {
                self.count("width")
            }
            _ => 1,
        }
    }
}
