use super::*;

fn trim(m: &str) -> f64 {
    match m {
        "open-arrow" => 9.,
        "triangle" | "diamond" => 12.,
        _ => 0.,
    }
}
fn inset(p: Point, q: Point, d: f64) -> Point {
    let dx = q.x - p.x;
    let dy = q.y - p.y;
    let s = if d == 0. {
        0.
    } else {
        (d / dx.hypot(dy)).min(1.)
    };
    Point {
        x: milli(p.x + dx * s),
        y: milli(p.y + dy * s),
    }
}
impl Wire<'_> {
    /// Build the SVG `<path d="...">` data string for this wire (`visible = true` trims under open markers).
    #[must_use]
    pub fn path_data(&self, visible: bool) -> String {
        let (a, b) = self.markers();
        let pts = &self.points;
        let n = pts.len() - 1;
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
        let mut out = format!("M {} {}", start.x, start.y);
        match self.curve {
            Curve::Line => write!(out, " L {} {}", end.x, end.y).unwrap(),
            Curve::Bezier => write!(
                out,
                " C {} {}, {} {}, {} {}",
                pts[1].x, pts[1].y, pts[2].x, pts[2].y, end.x, end.y
            )
            .unwrap(),
            Curve::Ortho => {
                let mut bridges = self.bridges.iter().peekable();
                for (i, p) in pts.windows(2).enumerate() {
                    let b = if i + 1 == n { end } else { p[1] };
                    if p[0].y == p[1].y {
                        write!(out, " H {}", b.x).unwrap();
                        continue;
                    }
                    let mut y = p[0].y;
                    while let Some(&&(_, q)) = bridges.peek().filter(|z| z.0 == i) {
                        let dr = 5. * (p[1].y - p[0].y).signum();
                        if y != q.y - dr {
                            write!(out, " V {}", q.y - dr).unwrap()
                        }
                        y = q.y + dr;
                        write!(out, " A 5 5 0 0 {} {} {y}", u8::from(dr < 0.), q.x).unwrap();
                        bridges.next();
                    }
                    if y != b.y {
                        write!(out, " V {}", b.y).unwrap()
                    }
                }
            }
        }
        out
    }
    fn marker_attrs(&self, p: &str, open: bool) -> String {
        let mut out = String::new();
        let (a, b) = self.markers();
        for (side, m) in [("start", a), ("end", b)] {
            if m != "none" && (trim(m) > 0.) == open {
                write!(out, " marker-{side}=\"url(#{p}-marker-{m})\"").unwrap()
            }
        }
        if !open && self.dashed() {
            out.push_str(" stroke-dasharray=\"7 5\"")
        }
        out
    }
}
impl Document<'_> {
    /// The order in which the wires are painted. One that closes a loop, as a connection written twice does, lies on wire that
    /// is drawn already, so there the color decides which is on top. Everywhere else the order of the source stays.
    pub(crate) fn paint_order(&self) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.wires.len()).collect();
        if self.wires.windows(2).all(|w| w[0].color == w[1].color) {
            return order;
        }
        let mut pins = HashMap::new();
        let mut nets = order.clone();
        let mut looped = false;
        for (i, w) in self.wires.iter().enumerate() {
            let [a, b] = [w.from, w.to].map(|t| *pins.entry(t).or_insert(i));
            looped |= net::root(&mut nets, a) == net::root(&mut nets, b) && a != i;
            net::union(&mut nets, a, i);
            net::union(&mut nets, b, i);
        }
        if looped {
            order.sort_by_cached_key(|&i| format::color(self.wires[i].color).1)
        }
        order
    }
    pub(super) fn traces(&self, p: &str, r: RenderOptions<'_>) -> Result<String> {
        let hook = r.mode == Mode::Full && r.wires;
        let embed = r.mode == Mode::EmbeddedCss;
        let ids = if hook { self.net_ids() } else { Vec::new() };
        let mut map = HashMap::new();
        let mut groups = Vec::<Vec<usize>>::new();
        for i in self.paint_order() {
            let w = &self.wires[i];
            let attr = w.marker_attrs(p, false);
            let key = (
                format::color(w.color),
                w.dashed(),
                w.option("signal").unwrap_or("electrical"),
                w.option("width").unwrap_or("1"),
            );
            let j = if hook || attr.contains("marker-") {
                groups.len()
            } else {
                *map.entry(key).or_insert(groups.len())
            };
            if j == groups.len() {
                groups.push(Vec::new())
            }
            groups[j].push(i)
        }
        let mut out = String::new();
        for (index, g) in groups.iter().enumerate() {
            let first = &self.wires[g[0]];
            let kind = first.option("signal").unwrap_or("electrical");
            let sig = if first.option("signal").is_some() && (kind != "electrical" || hook) {
                format!(" schematic-signal--{kind}")
            } else {
                String::new()
            };
            let id = if hook {
                format!("{p}-wire-{}-vector", g[0])
            } else {
                format!("{p}-wire-batch-{index}-vector")
            };
            if hook {
                let (a, b) = (self.endpoint(first.from), self.endpoint(first.to));
                write!(out,r#"<g class="schematic-wire{sig}" data-wire-source="{a}" data-wire-target="{b}" data-source-line="{}""#,first.line).unwrap();
                if let Some(j) = first.net {
                    if !ids[j].is_empty() {
                        write!(out, " data-net-id=\"{}\"", xml(&ids[j])).unwrap()
                    }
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
                        write!(out, " data-{k}=\"{x}\"").unwrap()
                    }
                }
                write!(
                    out,
                    r#" tabindex="0" role="group" aria-label="{} from {a} to {b}">"#,
                    first.option("relation").unwrap_or("signal")
                )
                .unwrap()
            } else if embed {
                out.push_str("<g class=\"schematic-wire\">")
            }
            let mut paths = Vec::new();
            let mut dots = Vec::new();
            let mut labels = String::new();
            for &i in g {
                let w = &self.wires[i];
                let open = w.marker_attrs(p, true);
                if !open.is_empty() {
                    write!(
                        out,
                        r#"<path {} d="{}" stroke-width="0"{open} />"#,
                        r.paint(w.color, "schematic-marker-carrier"),
                        w.path_data(false)
                    )
                    .unwrap()
                }
                paths.push(w.path_data(true));
                if w.option("relation").is_none() && w.markers().1 == "none" {
                    dots.push((*w.points.last().unwrap(), false))
                }
                if self.components[w.from.component]
                    .port(w.from.port)
                    .unwrap()
                    .point
                    != w.points[0]
                {
                    dots.push((w.points[0], true))
                }
                dots.extend(w.joins.iter().map(|&q| (q, true)));
                if let Some(s) = w.label() {
                    let pt = w.label_point();
                    write!(labels,r#"<text class="schematic-connection-label" {TEXT} x="{}" y="{}" text-anchor="middle" font-size="11">{}</text>"#,milli(pt.x),milli(pt.y-7.),render_math_label(s)).unwrap()
                }
            }
            let attr = if hook || embed {
                format!(" id=\"{id}\"")
            } else {
                String::new()
            };
            write!(
                out,
                r#"<path{attr} {} d="{}"{} />"#,
                r.paint(first.color, &format!("schematic-trace{sig}")),
                paths.join(" "),
                first.marker_attrs(p, false)
            )
            .unwrap();
            if hook || embed {
                out.push_str(&glow(&id, p))
            }
            if hook {
                for (q, j) in dots {
                    write!(
                        out,
                        r#"<circle {} cx="{}" cy="{}" r="3" />"#,
                        r.paint(
                            first.color,
                            if j {
                                "schematic-node-fill schematic-junction"
                            } else {
                                "schematic-node-fill"
                            }
                        ),
                        q.x,
                        q.y
                    )
                    .unwrap()
                }
            } else if !dots.is_empty() {
                let d = dots
                    .iter()
                    .map(|(q, _)| {
                        format!(
                            "M {} {} a 3 3 0 1 0 6 0 a 3 3 0 1 0 -6 0",
                            milli(q.x - 3.),
                            q.y
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                write!(
                    out,
                    r#"<path {} d="{d}" />"#,
                    r.paint(first.color, "schematic-node-fill")
                )
                .unwrap()
            }
            out.push_str(&labels);
            if hook || embed {
                out.push_str("</g>")
            }
            if out.len() > self.options.limits.svg_output_bytes {
                return Err(err(Limit, first.line, "SVG output limit"));
            }
        }
        Ok(out)
    }
}
