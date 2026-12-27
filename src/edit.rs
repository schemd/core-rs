use super::*;
use layout::Place;
use parse::{placement, quoted, tail, word};
use std::collections::HashMap;

/// Semantic source edit operation applied by [`patch_source`].
#[derive(Debug, Clone, Copy)]
pub enum Edit<'a> {
    /// Insert a new component declaration.
    AddComponent {
        /// Component kind (e.g. `"resistor"`).
        kind: &'a str,
        /// Unique component identifier.
        id: &'a str,
        /// Optional display label (empty for none).
        label: &'a str,
        /// Optional explicit center coordinates (draft placement when `None`).
        at: Option<Point>,
        /// Color token, alias, or CSS color.
        color: &'a str,
        /// Bracketed `key=value` options.
        options: &'a [(&'a str, &'a str)],
    },
    /// Remove an existing component declaration by ID.
    RemoveComponent {
        /// Component identifier to remove.
        id: &'a str,
        /// Also remove any connections and references that name `id`.
        remove_connections: bool,
    },
    /// Update a component's placement to explicit coordinates.
    Move {
        /// Component identifier to move.
        id: &'a str,
        /// New center coordinates.
        at: Point,
    },
    /// Replace or clear a component's display label.
    SetLabel {
        /// Component identifier to update.
        id: &'a str,
        /// New label text (empty clears the label).
        label: &'a str,
    },
    /// Set or remove one bracketed option on a component.
    SetOption {
        /// Component identifier to update.
        id: &'a str,
        /// Option key.
        key: &'a str,
        /// New value (`None` removes the option).
        value: Option<&'a str>,
    },
    /// Append a new connection between two endpoints.
    AddConnection {
        /// Source `component.port` endpoint.
        from: &'a str,
        /// Target `component.port` endpoint.
        to: &'a str,
        /// Wire stroke color.
        color: &'a str,
        /// Bracketed connection tokens (e.g. `"ortho"`, `"net=VCC"`).
        options: &'a [&'a str],
    },
    /// Remove the connection `(from, to)` and the currents that follow it.
    RemoveConnection {
        /// Source `component.port` endpoint.
        from: &'a str,
        /// Target `component.port` endpoint.
        to: &'a str,
    },
}
fn at(p: Point) -> String {
    format!(" at ({}, {})", format_number(p.x), format_number(p.y))
}
fn label(s: &str) -> String {
    if s.is_empty() {
        String::new()
    } else {
        format!(" \"{s}\"")
    }
}
fn options(kv: &[(&str, &str)]) -> String {
    format::bracket(
        &kv.iter()
            .map(|(k, v)| format!("{k}={}", format::value(v)))
            .collect::<Vec<_>>(),
    )
}
fn top<'a>(lines: &'a [&str]) -> impl Iterator<Item = usize> + 'a {
    let mut block = false;
    lines.iter().enumerate().filter_map(move |(i, line)| {
        let s = line.trim();
        if block {
            block = s != "}";
            return None;
        }
        block = s.starts_with("subcircuit ") && s.ends_with('{');
        (!block && !s.starts_with("//") && !s.is_empty()).then_some(i)
    })
}
fn connection(s: &str) -> Option<(&str, &str)> {
    let (a, mut b) = s.trim().split_once("->")?;
    b = b.trim_start();
    let (u, v) = (a.trim(), word(&mut b));
    parse::endpoint(u, 0).ok()?;
    parse::endpoint(v, 0).ok()?;
    Some((u, v))
}
fn reference(s: &str) -> Option<annotations::Syntax<'_>> {
    let s = s.trim();
    annotations::leads(s)
        .then(|| annotations::scan(s, 0).ok())
        .flatten()
}
/// Rows of the current references that follow one wire. Compilation resolves
/// port aliases and exposed terminals. In a source that does not compile, the
/// endpoints are compared as written.
fn currents(lines: &[&str], wire: usize, from: &str, to: &str) -> Vec<usize> {
    let part = |s: &str| s.split_once('.').map(|v| v.0.to_owned());
    let has_subcircuit = lines
        .iter()
        .any(|l| l.trim_start().starts_with("subcircuit "));
    let crossing: Vec<_> = top(lines)
        .filter_map(|i| Some((i, reference(lines[i])?)))
        .filter(|(_, r)| r.current() && (has_subcircuit || part(r.from) != part(r.to)))
        .collect();
    if crossing.is_empty() {
        return Vec::new();
    }
    let source = lines.join("\n");
    let mut compiler = Compiler::default();
    if let Ok(doc) = compiler.compile(&source) {
        let along = |a: &&Annotation<'_>| a.wire.is_some_and(|w| doc.wires()[w].line == wire + 1);
        return doc
            .annotations()
            .iter()
            .filter(along)
            .map(|a| a.line - 1)
            .collect();
    }
    crossing
        .iter()
        .filter(|(_, r)| [(from, to), (to, from)].contains(&(r.from, r.to)))
        .map(|(i, _)| *i)
        .collect()
}
struct Decl<'a> {
    head: &'a str,
    label: &'a str,
    after_label: &'a str,
    place: Place<'a>,
    tail: &'a str,
}
fn scan(raw: &str, line: usize) -> Result<Decl<'_>> {
    let mut s = raw.trim();
    let kind = word(&mut s);
    let head = &raw[..raw.len() - raw.trim_start().len() + kind.len()];
    let (label, after_label) = if s.starts_with('"') {
        let before = s;
        let l = quoted(&mut s, line)?;
        (l, &before[l.len() + 2..])
    } else {
        ("", raw[head.len()..].trim_end())
    };
    let place = placement(&mut s, line)?;
    Ok(Decl {
        head,
        label,
        after_label,
        place,
        tail: s,
    })
}
impl Decl<'_> {
    fn moved(&self, p: Point) -> String {
        format!("{}{}{} {}", self.head, label(self.label), at(p), self.tail)
    }
}
fn id(raw: &str) -> Option<&str> {
    raw.split_whitespace().next()?.split_once(':').map(|v| v.1)
}
impl Document<'_> {
    /// Freeze draft positions, optionally including relative declarations.
    pub fn materialize_placements(&self, source: &str, include_relative: bool) -> String {
        let map: HashMap<_, _> = self.components.iter().map(|c| (c.id, c.center)).collect();
        let lines: Vec<_> = source.split('\n').collect();
        let mut out = String::with_capacity(source.len());
        let mut offset = 0;
        for i in top(&lines) {
            let raw = lines[i];
            let Some(&pos) = id(raw).and_then(|k| map.get(k)) else {
                continue;
            };
            let Ok(d) = scan(raw, i + 1) else { continue };
            if matches!(d.place, Place::Draft)
                || include_relative && matches!(d.place, Place::Relative(_))
            {
                let start = raw.as_ptr() as usize - source.as_ptr() as usize;
                out.push_str(&source[offset..start]);
                out.push_str(&d.moved(pos));
                offset = start + raw.len();
            }
        }
        out.push_str(&source[offset..]);
        out
    }
}
/// Apply source edits in order. Errors leave the input unchanged.
pub fn patch_source(source: &str, edits: &[Edit<'_>]) -> Result<String> {
    use Edit::*;
    let mut rows: Vec<_> = source.lines().map(String::from).collect();
    for &e in edits {
        let lines: Vec<_> = rows.iter().map(String::as_str).collect();
        let find = |k: &str| top(&lines).find(|&i| id(lines[i]) == Some(k));
        let missing = || err(Reference, 0, "unknown edit target");
        match e {
            AddComponent {
                kind,
                id,
                label: l,
                at: p,
                color,
                options: opts,
            } => {
                if find(id).is_some() {
                    return Err(err(Reference, 0, "duplicate component id"));
                }
                let i = top(&lines)
                    .find(|&i| connection(lines[i]).is_some())
                    .map_or(lines.len(), |i| {
                        i - usize::from(i > 0 && lines[i - 1].trim().is_empty())
                    });
                rows.insert(
                    i,
                    format!(
                        "{kind}:{id}{}{} {color}{}",
                        label(l),
                        p.map(at).unwrap_or_default(),
                        options(opts)
                    ),
                )
            }
            RemoveComponent {
                id: k,
                remove_connections,
            } => {
                let idx = find(k).ok_or_else(missing)?;
                let mut drop = vec![idx];
                if remove_connections {
                    drop.extend(top(&lines).filter(|&i| {
                        let ends = reference(lines[i])
                            .map(|r| (r.from, r.to))
                            .or_else(|| connection(lines[i]));
                        ends.is_some_and(|(a, b)| {
                            [a, b]
                                .iter()
                                .any(|v| v.split_once('.').is_some_and(|v| v.0 == k))
                        })
                    }))
                }
                drop.sort_unstable();
                for i in drop.into_iter().rev() {
                    rows.remove(i);
                }
            }
            Move { id, .. } | SetLabel { id, .. } | SetOption { id, .. } => {
                let i = find(id).ok_or_else(missing)?;
                let d = scan(lines[i], i + 1)?;
                rows[i] = match e {
                    Move { at, .. } => d.moved(at),
                    SetLabel { label: l, .. } => format!("{}{}{}", d.head, label(l), d.after_label),
                    SetOption { key, value, .. } => {
                        let (color, mut attrs) =
                            tail(d.tail, i + 1, false, d.head.trim().starts_with("ic:"))?;
                        if let Some(v) = value {
                            if let Some(pair) = attrs.iter_mut().find(|e| e.0 == key) {
                                pair.1 = v
                            } else {
                                attrs.push((key, v))
                            }
                        } else {
                            attrs.retain(|e| e.0 != key)
                        }
                        let raw = lines[i].trim_end();
                        format!(
                            "{}{color}{}",
                            &raw[..raw.len() - d.tail.len()],
                            options(&attrs)
                        )
                    }
                    _ => unreachable!(),
                }
            }
            AddConnection {
                from,
                to,
                color,
                options: opts,
            } => rows.push(format!(
                "{from} -> {to} {color}{}",
                format::bracket(&opts.iter().map(|s| s.to_string()).collect::<Vec<_>>())
            )),
            RemoveConnection { from, to } => {
                let i = top(&lines)
                    .find(|&i| connection(lines[i]) == Some((from, to)))
                    .ok_or_else(missing)?;
                let mut drop = currents(&lines, i, from, to);
                drop.push(i);
                drop.sort_unstable();
                drop.dedup();
                for i in drop.into_iter().rev() {
                    rows.remove(i);
                }
            }
        }
    }
    let mut s = rows.join("\n");
    if source.ends_with('\n') && !rows.is_empty() {
        s.push('\n')
    }
    Ok(s)
}
