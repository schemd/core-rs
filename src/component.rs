use super::*;
use generated::{CONTROL_PINS, IN_PINS, OUT_PINS, TARGET_PINS};

/// Offset of pin `i` of `n` along `span`, all in thousandths. Halves round away from zero.
pub(crate) fn distributed(i: usize, n: usize, span: i32) -> i32 {
    let gaps = n as i64 + 1;
    let v = (2 * i as i64 + 2 - gaps) * i64::from(span);
    (v.signum() * ((v.abs() + gaps) / (2 * gaps))) as i32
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
            if let Some(&(_, r, _)) = s.options.iter().find(|&&(key, _, _)| key == k) {
                if !valid(r, v) {
                    let mut e = err(
                        Code::Option,
                        line,
                        format!("invalid value '{v}' for {kind} option '{k}'"),
                    )
                    .with_subcode(Subcode::MalformedOption);
                    if let Rule::Enum(values) = r {
                        let suggestion = diagnostics::closest_match(v, values.iter().copied());
                        let list = values.join(", ");
                        e = e.with_hint(match suggestion {
                            Some(m) => format!("did you mean '{m}'? valid values: {list}"),
                            None => format!("valid values for '{k}': {list}"),
                        });
                    }
                    return Err(e);
                }
            } else {
                let mut e = err(Code::Option, line, format!("unknown {kind} option '{k}'"))
                    .with_subcode(Subcode::MalformedOption);
                if let Some(m) =
                    diagnostics::closest_match(k, s.options.iter().map(|&(key, _, _)| key))
                {
                    e = e.with_hint(format!("did you mean '{m}'?"));
                }
                return Err(e);
            }
        }
        if get(&attrs, "fit").is_some() && get(&attrs, "orientation").is_some() {
            return Err(err(Code::Option, line, "fit conflicts with orientation")
                .with_subcode(Subcode::MalformedOption)
                .with_hint("remove either fit=wires or orientation=..."));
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
            fitted: false,
            labels: options.labels,
        };
        c.variant = (s.start..s.end)
            .find(|&i| {
                generated::WHEN_SETS[VARIANTS[i].when as usize]
                    .iter()
                    .all(|&(k, v)| c.option(k) == Some(v))
            })
            .ok_or_else(|| {
                let mut e = err(
                    Code::Option,
                    line,
                    "unsupported combination of component options",
                )
                .with_subcode(Subcode::MalformedOption);
                if kind == "inductor" && get(&c.attrs, "standard") == Some("iec") {
                    e = e.with_hint(
                        "only fixed inductors accept standard=iec; coupled and transformer inductors require standard=ieee",
                    );
                }
                e
            })?;
        let shape = &VARIANTS[c.variant];
        c.pins = Cow::Borrowed(generated::PIN_SETS[shape.pins as usize]);
        c.half = Point {
            x: f64::from(shape.size.0),
            y: f64::from(shape.size.1),
        };
        c.adapt()?;
        Ok(c)
    }
    /// Effective value, including part and sheet defaults.
    pub fn option(&self, k: &str) -> Option<&'a str> {
        if !self.attrs.is_empty() {
            if let Some(v) = get(&self.attrs, k) {
                return Some(v);
            }
            match (get(&self.attrs, "type"), k) {
                (Some("demux"), "inputs") | (Some("joiner"), "outputs") => return Some("1"),
                (Some("demux"), "outputs") => return Some("2"),
                (Some("full"), "inputs") => return Some("3"),
                _ => {}
            }
        }
        if k == "labels" && self.family != Family::Uml {
            return Some(match self.labels {
                Labels::Both => "both",
                Labels::None => "none",
                Labels::Id => "id",
                Labels::Value => "value",
            });
        }
        self.defaults
            .iter()
            .find(|a| a.0 == k && !a.2.is_empty())
            .map(|a| a.2)
    }
    /// Whether this kind accepts the option at all.
    pub(crate) fn has(&self, k: &str) -> bool {
        self.defaults.iter().any(|o| o.0 == k)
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
    pub(crate) fn stereotype(&self) -> Option<&str> {
        self.option("stereotype").or_else(|| {
            matches!(self.kind, "interface" | "enumeration" | "datatype").then_some(self.kind)
        })
    }
    /// Box width of a quantum gate, which grows with a parameter, phase or matrix.
    #[allow(clippy::manual_clamp)]
    pub(crate) fn gate_width(&self) -> f64 {
        let title = if self.kind == "qgate" && self.details().next().is_some() {
            text_width(self.label, 14., false)
        } else {
            16.
        };
        let rows = self.details().map(|s| text_width(s, 10., false));
        (rows.fold(title, f64::max) + 20.).max(50.).min(104.)
    }
    fn adapt(&mut self) -> Result<()> {
        if self.family == Family::Quantum && self.details().next().is_some() {
            self.half = Point {
                x: self.gate_width() / 2. + 23.,
                y: 25. + self.details().count() as f64 * 7.5,
            };
            for p in self.pins.to_mut() {
                p.1 = p.3 as i32 * (self.half.x * 1000.).round() as i32
            }
            return Ok(());
        }
        if self.kind == "ic" {
            return self.ic();
        }
        if self.family == Family::Uml {
            let old = self.half;
            if self.has("width") {
                let mut width = self.option("width").and_then(parse::decimal).unwrap_or(0.);
                let mut height = self.option("height").and_then(parse::decimal).unwrap_or(0.);
                if self.has("height") {
                    width = width.max(text_width(self.label, 12., false) + 28.);
                } else {
                    let mut widest = text_width(self.label, 13., true);
                    let mut counts = [0; 3];
                    for (i, key) in ["attributes", "operations", "details"].iter().enumerate() {
                        for row in self
                            .option(key)
                            .unwrap_or("")
                            .split(';')
                            .map(str::trim)
                            .filter(|r| !r.is_empty())
                        {
                            counts[i] += 1;
                            widest = widest.max(text_width(row, 12., false))
                        }
                    }
                    if self.kind == "state" {
                        width = width.max(widest + 28.);
                        height = (40 + 16 * counts[2]) as f64
                    } else {
                        height =
                            (36 + 24.max(16 * counts[0] + 8) + 24.max(16 * counts[1] + 8)) as f64;
                        if let Some(st) = self.stereotype() {
                            height += 14.;
                            widest = widest.max(text_width(&format!("«{st}»"), 11., false))
                        }
                        width = width.max(widest + 24.);
                    }
                }
                self.half.x = self.half.x.max(width / 2.);
                self.half.y = self.half.y.max(height / 2.);
            }
            if old != self.half {
                for pin in self.pins.to_mut() {
                    pin.1 = (pin.3 as f64 * self.half.x * 1000.).round() as i32;
                    pin.2 = (pin.4 as f64 * self.half.y * 1000.).round() as i32
                }
            }
            return Ok(());
        }
        // The generated tables leave out the terminals that follow a count.
        if self.family == Family::Digital && !matches!(self.kind, "logic" | "clock" | "buffer") {
            let (ni, no) = (self.count("inputs"), self.count("outputs"));
            let gate = self.option("standard").is_some();
            let h = if gate {
                48.max(ni.max(no) * 16)
            } else {
                52.max(ni.max(no) * 16 + 20)
            } as i32;
            self.half.y = f64::from(h / 2 + if gate { 0 } else { 16 });
            let mut pins = Vec::with_capacity(ni + no + 3);
            for (n, names, side) in [(ni, IN_PINS, -1), (no, OUT_PINS, 1)] {
                // A side with its own terminals keeps them. The counts set only the height.
                let own = self.pins.iter().filter(|p| p.3 == side).map(|p| p.0);
                let own: Vec<_> = own.collect();
                let names = if own.is_empty() { &names[..n] } else { &own };
                for (i, &name) in names.iter().enumerate() {
                    let name = if self.kind == "register" && i == 0 {
                        if side < 0 { "in" } else { "out" }
                    } else {
                        name
                    };
                    pins.push(Pin(
                        name,
                        (self.half.x * 1000.) as i32 * i32::from(side),
                        distributed(i, names.len(), h * 1000),
                        side,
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
        if self.family == Family::Quantum && (self.has("targets") || self.has("wires")) {
            let (nc, nt) = (self.count("controls"), self.count("targets"));
            let tracks = (nc + nt).max(self.count("wires"));
            let mut pins = Vec::with_capacity(3 * tracks);
            let y = |i: usize| (2 * i as i32 + 1 - tracks as i32) * 9000;
            for (names, nx) in [(IN_PINS, -1), (OUT_PINS, 1)] {
                for (i, &name) in names[..tracks].iter().enumerate() {
                    pins.push(Pin(name, nx * 42000, y(i), nx as i8, 0))
                }
            }
            for (i, &name) in CONTROL_PINS[..nc]
                .iter()
                .chain(&TARGET_PINS[..nt])
                .enumerate()
            {
                pins.push(Pin(name, 0, y(i), 0, -1))
            }
            self.half.y = 24f64.max(9. * tracks as f64 + 5.);
            self.pins = Cow::Owned(pins);
            self.aim()
        }
        Ok(())
    }
    /// The terminal on the lowest rail of a gate points down, and the others point up.
    pub(crate) fn aim(&mut self) {
        let low = self.pins.iter().map(|p| p.2).max();
        let single = self.pins.iter().filter(|p| p.3 < 0).count() < 2;
        for p in self.pins.to_mut().iter_mut().filter(|p| p.3 == 0) {
            p.4 = if !single && Some(p.2) == low { 1 } else { -1 }
        }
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
                        distributed(i, sizes[side], h as i32 * 1000),
                        sign as i8,
                        0,
                    )
                } else {
                    Pin(
                        name,
                        distributed(i, sizes[side], w as i32 * 1000),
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
        let mut pt = Point {
            x: p.1 as f64 / 1000.,
            y: p.2 as f64 / 1000.,
        };
        let mut normal = Point {
            x: p.3 as f64,
            y: p.4 as f64,
        };
        if self.turn != 0 {
            pt = pt.rotate(self.turn);
            normal = normal.rotate(self.turn);
        }
        Port {
            name: p.0,
            point: Point {
                x: milli(pt.x + self.center.x),
                y: milli(pt.y + self.center.y),
            },
            normal,
        }
    }
    /// Iterate over all canonical [`Port`]s of this component in sheet coordinates.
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
        if let Some(&canon) = get(generated::ALIAS_SETS[variant.aliases as usize], name).as_ref() {
            return lookup(canon).map(|p| self.place(*p));
        }
        (self.kind == "switch" && name == "out" && self.option("type") == Some("spdt"))
            .then(|| self.place(Pin("out", 42000, 0, 1, 0)))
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
