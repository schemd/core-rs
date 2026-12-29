use super::*;
use std::collections::{HashMap, HashSet};

pub(super) struct Link<'a> {
    pub from: (&'a str, &'a str),
    pub to: (&'a str, &'a str),
    pub line: usize,
    pub color: &'a str,
    pub attrs: Attrs<'a>,
}

/// Whether each wire is in a net in which connections close a loop, as a connection that is written twice does. A UML
/// connector has a net of its own, so there the connectors that share their ends stand for it.
pub fn looped(wires: &[Wire<'_>]) -> Vec<bool> {
    let mut pins = HashMap::new();
    let mut nets: Vec<_> = (0..wires.len()).collect();
    let mut closing = Vec::new();
    for (i, w) in wires.iter().enumerate() {
        let [a, b] = [w.from, w.to].map(|t| *pins.entry(t).or_insert(i));
        if a != i && root(&mut nets, a) == root(&mut nets, b) {
            closing.push(i)
        }
        union(&mut nets, a, i);
        union(&mut nets, b, i)
    }
    let mut key = |i: usize| match wires[i].option("relation") {
        Some(_) => (None, root(&mut nets, i)),
        None => (wires[i].net, 0),
    };
    let all: HashSet<_> = closing.into_iter().map(&mut key).collect();
    (0..wires.len()).map(|i| all.contains(&key(i))).collect()
}
/// The order in which the wires are painted. A net with a loop, as a connection written twice makes one, has wires that lie
/// on each other, so there the color decides which is on top. All other nets keep the order of the source.
pub fn paint_order(wires: &[Wire<'_>]) -> Vec<usize> {
    let mut order: Vec<_> = (0..wires.len()).collect();
    if wires.windows(2).all(|w| w[0].color == w[1].color) {
        return order;
    }
    let nets = looped(wires);
    let mut places = order.clone();
    places.retain(|&i| nets[i]);
    let mut sorted = places.clone();
    sorted.sort_by_cached_key(|&i| format::color(wires[i].color).1);
    for (place, wire) in places.into_iter().zip(sorted) {
        order[place] = wire
    }
    order
}
// Path halving avoids recursion even on a long chain of aliased net names.
fn root(parents: &mut [usize], mut i: usize) -> usize {
    while parents[i] != i {
        parents[i] = parents[parents[i]];
        i = parents[i]
    }
    i
}
fn union(p: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(p, a), root(p, b));
    p[a.max(b)] = a.min(b)
}
pub(super) fn resolve<'a>(
    parts: &[Component<'a>],
    ids: &HashMap<&str, usize>,
    (id, name): (&'a str, &'a str),
    line: usize,
) -> Result<Terminal<'a>> {
    let &component = ids.get(id).ok_or_else(|| {
        let mut e = err(Reference, line, format!("unknown component '{id}'"))
            .with_subcode(Subcode::UnknownComponent);
        if let Some(m) = diagnostics::closest_match(id, parts.iter().map(|c| c.id)) {
            e = e.with_hint(format!("did you mean '{m}'?"));
        }
        e
    })?;
    let p = parts[component].port(name).ok_or_else(|| {
        let valid: Vec<_> = parts[component].ports().map(|p| p.name).collect();
        let suggestion = diagnostics::closest_match(name, valid.iter().copied());
        let list = valid.join(", ");
        err(Reference, line, format!("unknown port {id}.{name}"))
            .with_subcode(Subcode::InvalidPort)
            .with_hint(match suggestion {
                Some(m) => format!(
                    "did you mean '{m}'? valid ports for {} {id}: {list}",
                    parts[component].kind
                ),
                None => format!("valid ports for {} {id}: {list}", parts[component].kind),
            })
    })?;
    Ok(Terminal {
        component,
        port: p.name,
    })
}
pub(super) fn connect<'a>(
    parts: &[Component<'a>],
    links: Vec<Link<'a>>,
    ids: &HashMap<&str, usize>,
) -> Result<(Vec<Wire<'a>>, Vec<Net<'a>>)> {
    let mut pins = HashMap::with_capacity(links.len() * 2);
    let mut names = HashMap::new();
    let mut parents: Vec<_> = (0..links.len()).collect();
    let mut wires = Vec::with_capacity(links.len());
    for (
        i,
        Link {
            from,
            to,
            line,
            color,
            attrs,
        },
    ) in links.into_iter().enumerate()
    {
        let from = resolve(parts, ids, from, line)?;
        let to = resolve(parts, ids, to, line)?;
        if from == to {
            return Err(err(Reference, line, "wire connects a terminal to itself")
                .with_subcode(Subcode::SelfConnection));
        }
        let width = get(&attrs, "width")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        let signal = get(&attrs, "relation").is_none();
        let trunk = if get(&attrs, "trunk").is_some() {
            let first = pins.contains_key(&from);
            if !signal || get(&attrs, "curve") != Some("ortho") || first == pins.contains_key(&to) {
                return Err(err(
                    Topology,
                    line,
                    "a trunk needs an orthogonal signal and one previously wired endpoint",
                ));
            }
            if get(&attrs, if first { "marker-start" } else { "marker-end" })
                .is_some_and(|m| m != "none")
            {
                return Err(err(Topology, line, "marker on trunk branch"));
            }
            Some(if first { Branch::Start } else { Branch::End })
        } else {
            None
        };
        for term in [from, to] {
            let expected = parts[term.component].width(term.port);
            if expected != width {
                let sub = if expected > 1 && width == 1 {
                    Subcode::BusWidthRequired
                } else {
                    Subcode::BusWidthMismatch
                };
                return Err(err(
                    Topology,
                    line,
                    format!(
                        "incompatible bus width on {}.{}: expected width={expected}, got {width}",
                        parts[term.component].id, term.port
                    ),
                )
                .with_subcode(sub)
                .with_hint(format!("set [width={expected}] on this connection")));
            }
            if signal {
                if let Some(j) = pins.insert(term, i) {
                    union(&mut parents, i, j)
                }
            }
        }
        if let Some(n) = get(&attrs, "net") {
            if !signal {
                return Err(err(Topology, line, "UML relations cannot name a net"));
            }
            if let Some(j) = names.insert(n, i) {
                union(&mut parents, i, j)
            }
        }
        let curve = match get(&attrs, "curve") {
            Some("ortho") => Curve::Ortho,
            Some("bezier") => Curve::Bezier,
            _ => Curve::Line,
        };
        wires.push(Wire {
            ordinal: i,
            from,
            to,
            line,
            curve,
            color,
            net: None,
            points: Vec::new(),
            bridges: Vec::new(),
            joins: Vec::new(),
            trunk,
            attrs,
        });
    }
    let mut nets = Vec::<Net>::new();
    for i in 0..wires.len() {
        let relation = wires[i].option("relation").is_some();
        let j = root(&mut parents, i);
        let name = wires[i].option("net");
        let signal = wires[i].option("signal").unwrap_or("electrical");
        let width = wires[i]
            .option("width")
            .and_then(|w| w.parse().ok())
            .unwrap_or(1);
        let idx = if let Some(idx) = wires[j].net {
            idx
        } else {
            nets.push(Net {
                terminals: Vec::with_capacity(2),
                line: wires[i].line,
                signal,
                width,
                name,
            });
            nets.len() - 1
        };
        let net = &mut nets[idx];
        if net.name.is_some() && name.is_some() && name != net.name
            || signal != net.signal
            || width != net.width
        {
            return Err(err(
                Topology,
                wires[i].line,
                "net names, domains or widths conflict",
            ));
        }
        net.name = net.name.or(name);
        for t in [wires[i].from, wires[i].to] {
            if relation || pins.remove(&t).is_some() {
                net.terminals.push(t)
            }
        }
        wires[i].net = Some(idx);
    }
    Ok((wires, nets))
}

/// Optional design-rule checks. Indices refer to the originating document.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finding {
    /// Two or more power/supply sources are tied to the same net.
    ShortedSupply {
        /// Index into [`Document::nets`].
        net: usize,
    },
    /// Multiple active drivers share one net.
    MultipleDrivers {
        /// Index into [`Document::nets`].
        net: usize,
    },
    /// Duplicate connection between the same pair of endpoints.
    DuplicateConnection {
        /// Line number of the first occurrence.
        first: usize,
        /// Line number of the duplicate occurrence.
        line: usize,
    },
    /// Component has no attached wires.
    UnconnectedComponent {
        /// Index into [`Document::components`].
        component: usize,
    },
    /// Circuit splits into multiple disconnected electrical subgraphs.
    DisconnectedSubcircuit {
        /// Number of disconnected component groups.
        groups: usize,
    },
}

impl Document<'_> {
    /// Check for likely wiring mistakes without adding cost to compilation.
    pub fn audit(&self) -> Vec<Finding> {
        let mut issues = Vec::new();
        for (net, n) in self.nets.iter().enumerate() {
            let mut supplies = 0;
            let mut drivers = 0;
            for t in &n.terminals {
                if matches!(
                    (self.components[t.component].kind, t.port),
                    ("source", "positive") | ("power" | "ground", "in")
                ) {
                    supplies += 1
                }
                if matches!(
                    t.port.trim_end_matches(|c: char| c.is_ascii_digit()),
                    "out" | "q"
                ) {
                    drivers += 1
                }
            }
            if supplies > 1 {
                issues.push(Finding::ShortedSupply { net })
            }
            if drivers > 1 && matches!(n.signal, "digital" | "classical") {
                issues.push(Finding::MultipleDrivers { net })
            }
        }
        let mut parent: Vec<_> = (0..self.components.len()).collect();
        let mut connected = vec![false; parent.len()];
        let mut seen = HashMap::new();
        for w in &self.wires {
            let (a, b) = (w.from, w.to);
            connected[a.component] = true;
            connected[b.component] = true;
            union(&mut parent, a.component, b.component);
            let first = *seen.entry((a.min(b), a.max(b))).or_insert(w.line);
            if first != w.line {
                issues.push(Finding::DuplicateConnection {
                    first,
                    line: w.line,
                })
            }
        }
        for (component, used) in connected.into_iter().enumerate() {
            if !used {
                issues.push(Finding::UnconnectedComponent { component })
            }
        }
        let groups = parent.iter().enumerate().filter(|(i, j)| *i == **j).count();
        if groups > 1 {
            issues.push(Finding::DisconnectedSubcircuit { groups })
        }
        issues
    }
}
