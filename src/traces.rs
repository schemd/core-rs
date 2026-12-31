use super::*;
use math::{Num as N, Raw as R};

fn trim(m: &str) -> f64 {
    match m {
        "open-arrow" => 9.,
        "triangle" | "diamond" => 12.,
        _ => 0.,
    }
}
fn inset(p: Point, q: Point, d: f64) -> Point {
    let (dx, dy) = (q.x - p.x, q.y - p.y);
    let s = if d == 0. {
        0.
    } else {
        (d / (dx * dx + dy * dy).sqrt()).min(1.)
    };
    Point {
        x: milli(p.x + dx * s),
        y: milli(p.y + dy * s),
    }
}
impl Wire<'_> {
    pub(super) fn write_path_data(&self, out: &mut String, visible: bool) {
        let ((a, b), pts, n) = (self.markers(), &self.points, self.points.len() - 1);
        let start = if visible {
            inset(pts[0], pts[1], trim(a))
        } else {
            pts[0]
        };
        let end = if visible {
            inset(pts[n], pts[n - 1], trim(b))
        } else {
            pts[n]
        };
        w!(out, "M {} {}", R(start.x), R(start.y));
        match self.curve {
            Curve::Line => w!(out, " L {} {}", R(end.x), R(end.y)),
            Curve::Bezier => w!(
                out,
                " C {} {}, {} {}, {} {}",
                R(pts[1].x),
                R(pts[1].y),
                R(pts[2].x),
                R(pts[2].y),
                R(end.x),
                R(end.y)
            ),
            Curve::Ortho => {
                let mut bridges = self.bridges.iter().peekable();
                for (i, p) in pts.windows(2).enumerate() {
                    let b = if i + 1 == n { end } else { p[1] };
                    if p[0].y == p[1].y {
                        w!(out, " H {}", R(b.x));
                        continue;
                    }
                    let mut y = p[0].y;
                    while let Some(&&(_, q)) = bridges.peek().filter(|z| z.0 == i) {
                        let dr = 5. * (p[1].y - p[0].y).signum();
                        let entry = milli(q.y - dr);
                        if y != entry {
                            w!(out, " V {}", N(entry));
                        }
                        y = milli(q.y + dr);
                        w!(out, " A 5 5 0 0 {} {} {}", u8::from(dr < 0.), R(q.x), N(y));
                        bridges.next();
                    }
                    if y != b.y {
                        w!(out, " V {}", R(b.y));
                    }
                }
            }
        }
    }
    /// Build the SVG `<path d="...">` data string for this wire (`visible = true` trims under open markers).
    #[must_use]
    pub fn path_data(&self, visible: bool) -> String {
        let mut out = String::with_capacity(self.points.len() * 14 + 16);
        self.write_path_data(&mut out, visible);
        out
    }
    fn has_markers(&self, open: bool) -> bool {
        let (a, b) = self.markers();
        (a != "none" && (trim(a) > 0.) == open) || (b != "none" && (trim(b) > 0.) == open)
    }
    fn write_marker_attrs(&self, out: &mut String, p: &str, open: bool) {
        let (a, b) = self.markers();
        for (side, m) in [("start", a), ("end", b)] {
            if m != "none" && (trim(m) > 0.) == open {
                w!(out, " marker-{side}=\"url(#{p}-marker-{m})\"");
            }
        }
        if !open && self.dashed() {
            out.push_str(" stroke-dasharray=\"7 5\"");
        }
    }
}
impl Document<'_> {
    /// See [`net::paint_order`].
    pub(crate) fn paint_order(&self) -> Vec<usize> {
        net::paint_order(&self.wires)
    }
    #[inline(never)]
    pub(super) fn write_traces(
        &self,
        out: &mut String,
        p: &str,
        r: RenderOptions<'_>,
    ) -> Result<()> {
        let (hook, embed) = (r.mode == Mode::Full && r.wires, r.mode == Mode::EmbeddedCss);
        let ids = if hook { self.net_ids() } else { Vec::new() };
        let (mut map, mut groups) = (FastMap::default(), Vec::<Vec<usize>>::new());
        for i in self.paint_order() {
            let w = &self.wires[i];
            let j = if hook || w.has_markers(false) {
                groups.len()
            } else {
                let key = (
                    format::color_cow(w.color),
                    w.dashed(),
                    w.option("signal").unwrap_or("electrical"),
                    w.option("width").unwrap_or("1"),
                );
                *map.entry(key).or_insert(groups.len())
            };
            if j == groups.len() {
                groups.push(Vec::new());
            }
            groups[j].push(i);
        }
        let (mut dots, mut labels) = (Vec::new(), String::new());
        for (index, g) in groups.iter().enumerate() {
            let first = &self.wires[g[0]];
            let kind = first.option("signal").unwrap_or("electrical");
            let sig = (first.option("signal").is_some() && (kind != "electrical" || hook))
                .then_some(kind);
            if hook {
                let (ac, bc) = (
                    self.components[first.from.component].id,
                    self.components[first.to.component].id,
                );
                out.push_str("<g class=\"schematic-wire");
                if let Some(k) = sig {
                    w!(out, " schematic-signal--{k}");
                }
                w!(
                    out,
                    r#"" data-wire-source="{ac}.{}" data-wire-target="{bc}.{}" data-source-line="{}""#,
                    first.from.port,
                    first.to.port,
                    first.line
                );
                if let Some(j) = first.net.filter(|&j| !ids[j].is_empty()) {
                    w!(out, " data-net-id=\"{}\"", Esc(&ids[j]));
                }
                for (k, v) in [
                    ("signal-kind", first.option("signal")),
                    ("bus-width", first.option("width")),
                    (
                        "wire-trunk",
                        first
                            .trunk
                            .map(|b| if b == Branch::Start { "from" } else { "to" }),
                    ),
                ] {
                    if let Some(x) = v {
                        w!(out, " data-{k}=\"{x}\"");
                    }
                }
                w!(
                    out,
                    r#" tabindex="0" role="group" aria-label="{} from {ac}.{} to {bc}.{}">"#,
                    first.option("relation").unwrap_or("signal"),
                    first.from.port,
                    first.to.port
                );
            } else if embed {
                out.push_str("<g class=\"schematic-wire\">");
            }
            dots.clear();
            labels.clear();
            for &i in g {
                let w = &self.wires[i];
                if w.has_markers(true) {
                    w!(
                        out,
                        "<path {} d=\"",
                        Paint(r, w.color, "schematic-marker-carrier", None)
                    );
                    w.write_path_data(out, false);
                    out.push_str("\" stroke-width=\"0\"");
                    w.write_marker_attrs(out, p, true);
                    out.push_str(" />");
                }
                if w.option("relation").is_none() && w.markers().1 == "none" {
                    dots.push((*w.points.last().unwrap(), false));
                }
                if self.components[w.from.component]
                    .port(w.from.port)
                    .unwrap()
                    .point
                    != w.points[0]
                {
                    dots.push((w.points[0], true));
                }
                dots.extend(w.joins.iter().map(|&q| (q, true)));
                if let Some(s) = w.label() {
                    let pt = w.label_point();
                    w!(
                        &mut labels,
                        r#"<text class="schematic-connection-label" {TEXT} x="{}" y="{}" text-anchor="middle" font-size="11">"#,
                        N(pt.x),
                        N(pt.y - 7.)
                    );
                    math::spans(&mut labels, s).unwrap();
                    labels.push_str("</text>");
                }
            }
            out.push_str("<path");
            if hook {
                w!(out, " id=\"{p}-wire-{}-vector\"", g[0]);
            } else if embed {
                w!(out, " id=\"{p}-wire-batch-{index}-vector\"");
            }
            w!(
                out,
                " {} d=\"",
                Paint(r, first.color, "schematic-trace", sig)
            );
            for (k, &i) in g.iter().enumerate() {
                if k > 0 {
                    out.push(' ');
                }
                self.wires[i].write_path_data(out, true);
            }
            out.push('"');
            first.write_marker_attrs(out, p, false);
            out.push_str(" />");
            if hook {
                w!(
                    out,
                    r##"<use class="schematic-glow-layer" href="#{p}-wire-{}-vector" filter="url(#{p}-schematic-glow-filter)" aria-hidden="true" pointer-events="none" />"##,
                    g[0]
                );
            } else if embed {
                w!(
                    out,
                    r##"<use class="schematic-glow-layer" href="#{p}-wire-batch-{index}-vector" filter="url(#{p}-schematic-glow-filter)" aria-hidden="true" pointer-events="none" />"##
                );
            }
            if hook {
                for &(q, j) in &dots {
                    let cls = if j {
                        "schematic-node-fill schematic-junction"
                    } else {
                        "schematic-node-fill"
                    };
                    w!(
                        out,
                        r#"<circle {} cx="{}" cy="{}" r="3" />"#,
                        Paint(r, first.color, cls, None),
                        R(q.x),
                        R(q.y)
                    );
                }
            } else if !dots.is_empty() {
                w!(
                    out,
                    "<path {} d=\"",
                    Paint(r, first.color, "schematic-node-fill", None)
                );
                for (k, &(q, _)) in dots.iter().enumerate() {
                    w!(
                        out,
                        "{}M {} {} a 3 3 0 1 0 6 0 a 3 3 0 1 0 -6 0",
                        if k > 0 { " " } else { "" },
                        N(q.x - 3.),
                        R(q.y)
                    );
                }
                out.push_str("\" />");
            }
            out.push_str(&labels);
            if hook || embed {
                out.push_str("</g>");
            }
            if out.len() > self.options.limits.svg_output_bytes {
                return Err(err(Limit, first.line, "SVG output limit"));
            }
        }
        Ok(())
    }
}
