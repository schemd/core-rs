use super::*;
use std::fmt::Write;
/// Geometry snapshot format version emitted by [`Document::snapshot`].
pub const SNAPSHOT_VERSION: u8 = 1;
/// Format a numeric coordinate matching `@schemd/core`'s canonical 3-decimal rounding.
#[must_use]
pub fn format_number(n: f64) -> String {
    let mut s = String::new();
    let _ = math::write_scaled(&mut s, (n * 1000. + 0.5).floor() as i64, 1000, false);
    s
}
pub(crate) fn color_cow(s: &str) -> (&'static str, Cow<'_, str>) {
    if !s.contains('(') && !s.bytes().any(|b| b.is_ascii_uppercase()) {
        let v = s.trim_start_matches('#');
        if s.starts_with('#') && v.bytes().all(|b| b.is_ascii_hexdigit()) {
            return ("css", Cow::Borrowed(s));
        }
        return (
            if generated::COLORS.contains(&v) {
                "token"
            } else {
                "alias"
            },
            Cow::Borrowed(v),
        );
    }
    let (k, v) = color(s);
    (k, Cow::Owned(v))
}
#[inline(never)]
pub(crate) fn color(s: &str) -> (&'static str, String) {
    if let Some((name, body)) = s.split_once('(') {
        let mut v = body
            .trim_end_matches(')')
            .split([',', '/', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let channels = v.by_ref().take(3).collect::<Vec<_>>().join(" ");
        return (
            "css",
            format!(
                "{}({channels}{})",
                name[..3].to_ascii_lowercase(),
                v.next().map_or(String::new(), |a| format!(" / {a}"))
            ),
        );
    }
    let v = s.trim_start_matches('#').to_ascii_lowercase();
    if s.starts_with('#') && v.bytes().all(|b| b.is_ascii_hexdigit()) {
        return ("css", s.to_ascii_lowercase());
    }
    (
        if generated::COLORS.contains(&v.as_str()) {
            "token"
        } else {
            "alias"
        },
        v,
    )
}
/// Validate and classify a color token as `("token" | "alias" | "css", canonical_value)`.
pub fn parse_color(s: &str) -> Result<(&'static str, String)> {
    if !parse::valid_color(s.trim()) {
        return Err(err(Code::Option, 1, "invalid color"));
    }
    Ok(color(s.trim()))
}
pub(crate) fn paint(s: &str) -> String {
    let (k, v) = color(s);
    if k == "css" { v } else { format!("#{v}") }
}
pub(crate) fn value(s: &str) -> String {
    if s.is_empty() || s.contains(char::is_whitespace) {
        format!("\"{s}\"")
    } else {
        s.into()
    }
}
pub(crate) fn bracket(options: &[String]) -> String {
    if options.is_empty() {
        String::new()
    } else {
        format!(" [{}]", options.join(" "))
    }
}
impl<'a> Wire<'a> {
    /// Anchor point for this wire's callout label.
    #[must_use]
    pub fn label_point(&self) -> Point {
        if let [a, b, c, d] = self.points.as_slice() {
            if self.curve == Curve::Bezier {
                return Point {
                    x: (a.x + 3. * b.x + 3. * c.x + d.x) / 8.,
                    y: (a.y + 3. * b.y + 3. * c.y + d.y) / 8.,
                };
            }
        }
        let length = |p: &[Point]| (p[0].x - p[1].x).abs() + (p[0].y - p[1].y).abs();
        let mut rem = self.points.windows(2).map(length).sum::<f64>() / 2.;
        for p in self.points.windows(2) {
            let len = length(p);
            if rem <= len && len > 0. {
                return p[0].offset(
                    milli((p[1].x - p[0].x) * rem / len),
                    milli((p[1].y - p[0].y) * rem / len),
                );
            }
            rem -= len
        }
        self.points.last().copied().unwrap_or_default()
    }
    /// Bounding rectangle of this wire's callout label, if present.
    #[must_use]
    pub fn label_rect(&self) -> Option<Rect> {
        let half = milli(text_width(self.label()?, 11., false) / 2. + 3.);
        let p = self.label_point();
        Some(Rect {
            l: p.x - half,
            t: p.y - 20.,
            r: p.x + half,
            b: p.y,
        })
    }
    /// Routed polyline vertices including expanded bridge arc points.
    #[must_use]
    pub fn vertices(&self) -> Cow<'_, [Point]> {
        if self.bridges.is_empty() {
            return Cow::Borrowed(&self.points);
        }
        let mut out = Vec::with_capacity(self.points.len() + self.bridges.len() * 3);
        let mut bridges = self.bridges.iter().peekable();
        for (i, &p) in self.points.iter().enumerate() {
            out.push(p);
            while let Some(&&(_, q)) = bridges.peek().filter(|b| b.0 == i) {
                let r = 5. * (self.points[i + 1].y - p.y).signum();
                out.extend([q.offset(0., -r), q.offset(-5., 0.), q.offset(0., r)]);
                bridges.next();
            }
        }
        Cow::Owned(out)
    }
    /// Resolved `(start_marker, end_marker)` names for this wire.
    #[must_use]
    pub fn markers(&self) -> (&'a str, &'a str) {
        let rel = self.option("relation").unwrap_or("");
        (
            self.option("marker-start").unwrap_or(match rel {
                "aggregation" => "diamond",
                "composition" => "diamond-filled",
                _ => "none",
            }),
            self.option("marker-end").unwrap_or(match rel {
                "generalization" | "realization" => "triangle",
                "dependency" | "message" | "asynchronous" | "return" | "control-flow"
                | "object-flow" | "transition" | "include" | "extend" => "open-arrow",
                "synchronous" => "arrow",
                _ => "none",
            }),
        )
    }
    fn default_dash(&self) -> bool {
        matches!(
            self.option("relation"),
            Some("dependency" | "realization" | "return" | "include" | "extend")
        )
    }
    /// Whether this wire should be rendered with a dashed stroke.
    #[must_use]
    pub fn dashed(&self) -> bool {
        self.option("stroke")
            .map_or_else(|| self.default_dash(), |s| s == "dashed")
    }
    /// Effective callout label text (explicit `label=...` or UML stereotype).
    #[must_use]
    pub fn label(&self) -> Option<&'a str> {
        self.option("label").or(match self.option("relation") {
            Some("include") => Some("«include»"),
            Some("extend") => Some("«extend»"),
            _ => None,
        })
    }
    /// Canonical curve name (`"line"`, `"ortho"`, or `"bezier"`).
    #[must_use]
    pub fn curve_name(&self) -> &'static str {
        match self.curve {
            Curve::Line => "line",
            Curve::Ortho => "ortho",
            Curve::Bezier => "bezier",
        }
    }
}
impl Component<'_> {
    /// Format this component as a canonical single-line schemd declaration.
    #[must_use]
    pub fn declaration(&self, standard: Standard) -> String {
        const KEYS: &str = "type core dots style control operator parameter phase matrix controls targets wires inputs outputs standard left right top bottom stereotype attributes operations details width height fit orientation labels label-pos";
        let mut opts = vec![];
        let ty = self.option("type");
        for key in KEYS.split(' ') {
            let Some(&(_, rule, default)) = self.defaults.iter().find(|o| o.0 == key) else {
                continue;
            };
            if self.family == Family::Uml && matches!(key, "width" | "height") {
                opts.push(format!(
                    "{key}={}",
                    format_number(
                        2. * if key == "width" {
                            self.half.x
                        } else {
                            self.half.y
                        }
                    )
                ));
                continue;
            }
            let default = match (key, ty) {
                ("standard", _) if self.kind == "inductor" && ty != Some("fixed") => continue,
                ("standard", _) if standard == Standard::Iec => "iec",
                ("inputs", Some("demux")) | ("outputs", Some("joiner")) => "1",
                ("outputs", Some("demux")) => "2",
                ("inputs", Some("full")) => "3",
                _ => default,
            };
            let v = match key {
                "stereotype" => self.stereotype(),
                "labels" => get(&self.attrs, key),
                _ => self.option(key),
            };
            let Some(v) = v.filter(|&v| v != default || default.is_empty()) else {
                continue;
            };
            let token = match rule {
                Rule::Rows(..) | Rule::Pins(_) => {
                    if v.trim().is_empty() {
                        continue;
                    }
                    let pins = matches!(rule, Rule::Pins(_));
                    let values: Vec<_> = v
                        .split(if pins { ',' } else { ';' })
                        .map(str::trim)
                        .collect();
                    format!("\"{}\"", values.join(if pins { "," } else { "; " }))
                }
                Rule::Range(..) => self.count(key).to_string(),
                _ => value(v),
            };
            opts.push(format!("{key}={token}"))
        }
        let label = if self.label.is_empty() {
            String::new()
        } else {
            format!(" \"{}\"", self.label)
        };
        format!(
            "{}:{}{label} at ({}, {}) {}{}",
            self.kind,
            self.id,
            format_number(self.center.x),
            format_number(self.center.y),
            paint(self.color),
            bracket(&opts)
        )
    }
}
impl Document<'_> {
    /// Format a [`Terminal`] as `"<component_id>.<port>"`.
    #[must_use]
    pub fn endpoint(&self, t: Terminal<'_>) -> String {
        format!("{}.{}", self.components[t.component].id, t.port)
    }
    /// Format the entire document as canonical schemd DSL source using its own drafting standard.
    #[must_use]
    pub fn format(&self) -> String {
        self.format_with(self.options.standard)
    }
    /// Format the entire document as canonical schemd DSL source using `standard`.
    #[must_use]
    pub fn format_with(&self, standard: Standard) -> String {
        let mut out = String::new();
        for c in &self.components {
            writeln!(out, "{}", c.declaration(standard)).unwrap()
        }
        if !self.wires.is_empty() {
            out.push('\n')
        }
        for w in &self.wires {
            let mut attrs = Vec::new();
            if w.curve != Curve::Line {
                attrs.push(w.curve_name().to_string())
            }
            for key in ["signal", "relation"] {
                if let Some(v) = w.option(key) {
                    attrs.push(v.to_string())
                }
            }
            if w.dashed() {
                attrs.push("dashed".into())
            } else if w.default_dash() {
                attrs.push("solid".into())
            }
            let (a, b) = w.markers();
            if a != "none" {
                attrs.push(format!("marker-start={a}"))
            }
            if b != "none" {
                attrs.push(format!("marker-end={b}"))
            }
            for k in ["net", "width"] {
                if let Some(v) = w.option(k) {
                    attrs.push(format!("{k}={v}"))
                }
            }
            if w.trunk.is_some() {
                attrs.push("trunk".into())
            }
            if let Some(v) = w.label() {
                attrs.push(format!("label={}", value(v)))
            }
            writeln!(
                out,
                "{} -> {} {}{}",
                self.endpoint(w.from),
                self.endpoint(w.to),
                paint(w.color),
                bracket(&attrs)
            )
            .unwrap()
        }
        if !self.annotations.is_empty() {
            out.push('\n')
        }
        for a in &self.annotations {
            writeln!(
                out,
                "{}",
                annotations::declaration(
                    a.quantity,
                    a.label,
                    a.side,
                    [&self.endpoint(a.from), &self.endpoint(a.to)],
                    &paint(a.color),
                )
            )
            .unwrap()
        }
        out
    }
    pub(crate) fn net_ids(&self) -> Vec<String> {
        let mut n = 0;
        let mut ids = vec![String::new(); self.nets.len()];
        for w in &self.wires {
            if let Some(i) = w.net {
                if ids[i].is_empty() && w.option("relation").is_none() {
                    ids[i] = self.nets[i].name.map_or_else(
                        || {
                            n += 1;
                            format!("${n}")
                        },
                        String::from,
                    )
                }
            }
        }
        ids
    }
    /// Emit the canonical deterministic geometry snapshot matching `@schemd/core/snapshot`.
    #[must_use]
    pub fn snapshot(&self) -> String {
        use math::{Fixed3 as F, Num as N};
        let Sheet {
            x,
            y,
            width,
            height,
        } = self.sheet;
        let mut out = format!(
            "schemd-snapshot {SNAPSHOT_VERSION}\nbounds {}x{}",
            N(width),
            N(height)
        );
        if self.options.bounds.is_none() {
            w!(&mut out, " at {},{}", N(x), N(y));
        }
        out.push('\n');
        for c in &self.components {
            let r = c.rectangle();
            w!(
                &mut out,
                "component {} {} rect=({},{},{},{}) at=({},{})",
                c.id,
                c.kind,
                F(milli(r.l)),
                F(milli(r.t)),
                F(milli(r.r) - milli(r.l)),
                F(milli(r.b) - milli(r.t)),
                F(c.center.x),
                F(c.center.y)
            );
            if let Some(o) = get(&c.attrs, "orientation") {
                w!(&mut out, " orient={o}");
            }
            let (k, v) = color(c.color);
            w!(&mut out, " color={k}:{v}\n");
        }
        let ids = self.net_ids();
        for w in &self.wires {
            let ((a, b), (k, v)) = (w.markers(), color(w.color));
            w!(
                &mut out,
                "trace {}->{} curve={} markers={a}/{b} color={k}:{v}",
                self.endpoint(w.from),
                self.endpoint(w.to),
                w.curve_name()
            );
            if let Some(width) = w.option("width") {
                w!(&mut out, " width={width}");
            }
            let net = w
                .net
                .map(|i| ids[i].as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("none");
            w!(&mut out, " net={net} vertices=[");
            for (i, p) in w.vertices().iter().enumerate() {
                w!(
                    &mut out,
                    "{}({},{})",
                    if i != 0 { "," } else { "" },
                    F(p.x),
                    F(p.y)
                );
            }
            out.push_str("]\n")
        }
        out
    }
}
