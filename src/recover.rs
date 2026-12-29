use super::*;
use std::fmt::Write;

/// A component recovered from a full-mode schemd SVG.
#[derive(Debug)]
pub struct RecoveredNode {
    /// Component identifier.
    pub id: String,
    /// Canonical component kind.
    pub kind: String,
    /// Component display label.
    pub label: String,
    /// Recovered center coordinates.
    pub center: Point,
    /// Original one-based source line.
    pub line: usize,
    /// Optional quarter-turn orientation string.
    pub orientation: Option<String>,
    /// Optional `fit` attribute value.
    pub fit: Option<String>,
    /// Recovered color token or CSS value.
    pub color: String,
}
/// A wire or relation recovered from a full-mode schemd SVG.
#[derive(Debug)]
pub struct RecoveredWire {
    /// Source `component.port` endpoint.
    pub from: String,
    /// Target `component.port` endpoint.
    pub to: String,
    /// Original one-based source line.
    pub line: usize,
    /// Wire routing curve.
    pub curve: Curve,
    /// Recovered color token or CSS value.
    pub color: String,
    /// Optional explicit net name.
    pub net: Option<String>,
    /// Optional signal domain.
    pub signal: Option<String>,
    /// Optional bus width.
    pub width: Option<u16>,
    /// Whether this wire branched from a trunk.
    pub trunk: bool,
    /// Start and end marker names.
    pub markers: [String; 2],
}
/// A directed voltage or current reference recovered from a full-mode schemd SVG.
#[derive(Debug)]
pub struct RecoveredAnnotation {
    /// Quantity with its style or position.
    pub quantity: Quantity,
    /// Display label (empty if none was supplied).
    pub label: String,
    /// First `component.port` endpoint.
    pub from: String,
    /// Second `component.port` endpoint.
    pub to: String,
    /// Original one-based source line.
    pub line: usize,
    /// Side requested in the source.
    pub side: AnnotationSide,
    /// Recovered color token or CSS value.
    pub color: String,
}
/// Result of decompiling a full-mode schemd SVG via [`parse_schematic_svg`].
#[derive(Debug)]
pub struct Recovery {
    /// Recovered component nodes.
    pub components: Vec<RecoveredNode>,
    /// Recovered wire connections.
    pub connections: Vec<RecoveredWire>,
    /// Recovered directed voltage and current references.
    pub annotations: Vec<RecoveredAnnotation>,
    /// Reconstructed schemd DSL source.
    pub source: String,
    /// Categories of source metadata not preserved in SVG attributes.
    pub lost: Vec<&'static str>,
}
fn attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let bytes = tag.as_bytes();
    let kb = key.as_bytes();
    let mut i = 0;
    while i + kb.len() + 3 <= bytes.len() {
        if bytes[i] == b' '
            && bytes[i + 1..i + 1 + kb.len()] == *kb
            && bytes[i + 1 + kb.len()] == b'='
            && bytes[i + 2 + kb.len()] == b'"'
        {
            let start = i + 3 + kb.len();
            let end = tag[start..].find('"')?;
            return Some(&tag[start..start + end]);
        }
        i += 1;
    }
    None
}
fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let (ch, skip) = if rest.starts_with("&amp;") {
            ('&', 5)
        } else if rest.starts_with("&lt;") {
            ('<', 4)
        } else if rest.starts_with("&gt;") {
            ('>', 4)
        } else if rest.starts_with("&quot;") {
            ('"', 6)
        } else if rest.starts_with("&#39;") {
            ('\'', 5)
        } else if rest.starts_with("&apos;") {
            ('\'', 6)
        } else {
            ('&', 1)
        };
        out.push(ch);
        rest = &rest[skip..];
    }
    out.push_str(rest);
    out
}
fn class(tag: &str, cls: &str) -> bool {
    attr(tag, "class").is_some_and(|v| v.split_ascii_whitespace().any(|s| s == cls))
}
fn paint(tag: &str) -> String {
    let words = attr(tag, "class").unwrap_or("").split_ascii_whitespace();
    for s in words {
        if let Some(k) = s.strip_prefix("schematic-color--").or_else(|| {
            s.strip_prefix("schematic-token--")
                .filter(|k| generated::COLORS.contains(k))
        }) {
            if k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return format!("#{k}");
            }
        }
    }
    let css = attr(tag, "style")
        .and_then(|s| s.split_once("--schematic-vector:").map(|v| v.1))
        .or_else(|| attr(tag, "color"));
    if let Some(s) = css {
        if parse::valid_color(s) {
            return s.into();
        }
    }
    "#slate".into()
}
/// Best-effort recovery from a full-mode schemd SVG. Never interprets XML
/// declarations, entities outside the built-in set, stylesheets or scripts.
pub fn parse_schematic_svg(svg: &str) -> Result<Recovery> {
    if !svg.contains("data-node-id=") {
        return Err(err(Syntax, 0, "missing node hooks, use full mode"));
    }
    let mut components = Vec::new();
    let mut connections = Vec::new();
    let mut annotations = Vec::new();
    let mut source = String::new();
    let mut tags = svg
        .split('<')
        .filter_map(|v| v.split_once('>').map(|pair| pair.0));
    while let Some(group) = tags.next() {
        if !group.starts_with("g ")
            || !["component", "wire", "annotation"]
                .iter()
                .any(|k| class(group, &format!("schematic-{k}")))
        {
            continue;
        }
        let mut depth = 1usize;
        let mut color = None;
        let mut carrier = "";
        let mut trace = "";
        for tag in tags.by_ref() {
            if tag.starts_with("g ") && !tag.ends_with('/') || tag == "g" {
                depth += 1
            }
            if tag == "/g" {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            if color.is_none()
                && class(tag, "schematic-token")
                && !class(tag, "schematic-port-hotspot")
            {
                color = Some(paint(tag))
            }
            if class(tag, "schematic-trace") {
                trace = tag
            }
            if class(tag, "schematic-marker-carrier") {
                carrier = tag
            }
        }
        let Some(line) = attr(group, "data-source-line").and_then(|v| v.parse().ok()) else {
            continue;
        };
        let color = color.unwrap_or_else(|| "#slate".into());
        let data = |k| attr(group, k).map(unescape);
        if let (Some(id), Some(kind), Some(label), Some(pos)) = (
            data("data-node-id"),
            data("data-node-kind"),
            data("data-node-label"),
            attr(group, "transform"),
        ) {
            let Some((a, b)) = pos
                .strip_prefix("translate(")
                .and_then(|s| s.strip_suffix(')'))
                .and_then(|s| s.split_once(' '))
            else {
                continue;
            };
            let (Some(x), Some(y)) = (parse::decimal(a), parse::decimal(b)) else {
                continue;
            };
            let orientation = data("data-orientation");
            let fit = data("data-fit");
            write!(source, "{kind}:{id}").unwrap();
            if !label.is_empty() {
                write!(source, " \"{label}\"").unwrap()
            }
            write!(source, " at ({x}, {y}) {color}").unwrap();
            if let Some(v) = &orientation {
                write!(source, " [orientation={v}]").unwrap()
            } else if let Some(v) = &fit {
                write!(source, " [fit={v}]").unwrap()
            }
            source.push('\n');
            components.push(RecoveredNode {
                id,
                kind,
                label,
                center: Point { x, y },
                line,
                orientation,
                fit,
                color,
            })
        } else if let (Some(from), Some(to), Some(d)) = (
            data("data-wire-source"),
            data("data-wire-target"),
            attr(trace, "d"),
        ) {
            let markers = ["marker-start", "marker-end"].map(|k| {
                attr(carrier, k)
                    .or_else(|| attr(trace, k))
                    .and_then(|v| v.rsplit_once("-marker-")?.1.strip_suffix(')'))
                    .filter(|s| generated::MARKERS.contains(s))
                    .unwrap_or("none")
                    .to_string()
            });
            let curve = if d.contains(" C ") {
                Curve::Bezier
            } else if d.contains(" H ") || d.contains(" V ") {
                Curve::Ortho
            } else {
                Curve::Line
            };
            let place = attr(trace, "id")
                .and_then(|v| {
                    v.strip_suffix("-vector")?
                        .rsplit_once("-wire-")?
                        .1
                        .parse()
                        .ok()
                })
                .unwrap_or(line);
            let wire = RecoveredWire {
                from,
                to,
                line,
                curve,
                color,
                markers,
                net: data("data-net-id"),
                signal: data("data-signal-kind"),
                width: attr(group, "data-bus-width").and_then(|s| s.parse().ok()),
                trunk: data("data-wire-trunk").is_some(),
            };
            connections.push((place, wire))
        } else if let (Some(name @ ("voltage" | "current")), Some(from), Some(to), Some(label)) = (
            attr(group, "data-annotation-quantity"),
            data("data-annotation-from"),
            data("data-annotation-to"),
            data("data-annotation-label"),
        ) {
            let raw = |k| attr(group, k);
            let Ok(quantity) = Quantity::parse(
                name,
                raw("data-annotation-style"),
                raw("data-annotation-pos"),
            ) else {
                continue;
            };
            annotations.push(RecoveredAnnotation {
                quantity,
                label,
                from,
                to,
                line,
                side: raw("data-annotation-side")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(AnnotationSide::Auto),
                color,
            })
        }
    }
    // Wires that lie on each other are painted by color, and a trunk needs the order of the source. The id of a trace has its
    // place there. The line does not suffice, as every instance of a subcircuit has the same lines.
    connections.sort_by_key(|w: &(usize, RecoveredWire)| w.0);
    let connections: Vec<_> = connections.into_iter().map(|w| w.1).collect();
    let mut lost = vec!["component-variant"];
    if connections.iter().any(|w| w.net.is_some()) {
        lost.push("net-name")
    }
    if !connections.is_empty() {
        source.push('\n')
    }
    for w in &connections {
        let mut opts = vec![format!("{:?}", w.curve).to_lowercase()];
        if let Some(v) = &w.signal {
            opts.push(v.clone())
        }
        if let Some(n) = w.width {
            opts.push(format!("width={n}"))
        }
        if w.trunk {
            opts.push("trunk".into())
        }
        for (k, v) in ["start", "end"].iter().zip(&w.markers) {
            if v != "none" {
                opts.push(format!("marker-{k}={v}"))
            }
        }
        writeln!(
            source,
            "{} -> {} {}{}",
            w.from,
            w.to,
            w.color,
            format::bracket(&opts)
        )
        .unwrap()
    }
    if !annotations.is_empty() {
        source.push('\n')
    }
    for a in &annotations {
        source.push_str(&annotations::declaration(
            a.quantity,
            &a.label,
            a.side,
            [&a.from, &a.to],
            &a.color,
        ));
        source.push('\n')
    }
    source.pop();
    Ok(Recovery {
        components,
        connections,
        annotations,
        source,
        lost,
    })
}
