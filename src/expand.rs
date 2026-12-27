//! Optional scratch storage for parameterized blocks. Flat sources bypass expansion.
use super::*;
use layout::Place;
use parse::{endpoint, ident, placement, quoted, word};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// Reusable storage for nested blocks. Flat input borrows the original source.
/// Drop the returned document before reusing this compiler.
#[derive(Default)]
pub struct Compiler {
    dsl: String,
    source: String,
    lines: Vec<usize>,
}

impl Compiler {
    /// Compile schemd source (including `subcircuit` definitions) with default [`Options`].
    pub fn compile<'a>(&'a mut self, source: &'a str) -> Result<Document<'a>> {
        self.compile_with(source, Options::default())
    }
    /// Compile schemd source (including `subcircuit` definitions) with explicit [`Options`].
    pub fn compile_with<'a>(
        &'a mut self,
        source: &'a str,
        options: Options<'a>,
    ) -> Result<Document<'a>> {
        compile_inner(source, options, &mut self.source, &mut self.lines)
    }
    pub(crate) fn compile_owned_dsl<'a>(
        &'a mut self,
        dsl: String,
        options: Options<'a>,
    ) -> Result<Document<'a>> {
        self.dsl = dsl;
        compile_inner(&self.dsl, options, &mut self.source, &mut self.lines)
    }
}

fn compile_inner<'a>(
    source: &'a str,
    options: Options<'a>,
    scratch: &'a mut String,
    lines_buf: &mut Vec<usize>,
) -> Result<Document<'a>> {
    let max = options.limits.source_characters;
    if source.len() > max.saturating_mul(3) || !source.contains("subcircuit") {
        return compile_with(source, options);
    }
    if source.len() > max && source.encode_utf16().count() > max {
        return Err(err(Limit, 1, "source character limit"));
    }
    let mut top = vec![];
    let mut defs = HashMap::new();
    let mut open: Option<(&str, Block)> = None;
    for (i, raw) in source.lines().enumerate() {
        let line = i + 1;
        let s = raw.trim();
        if s.is_empty() || s.starts_with("//") {
            continue;
        }
        if let Some(header) = s.strip_prefix("subcircuit ") {
            let mut header = header
                .trim()
                .strip_suffix('{')
                .ok_or_else(|| err(Syntax, line, "expected {"))?
                .trim();
            let name = word(&mut header);
            if open.is_some()
                || !ident(name, false)
                || schema(name).is_some()
                || defs.contains_key(name)
            {
                return Err(err(Syntax, line, "invalid or duplicate block definition"));
            }
            open = Some((
                name,
                Block {
                    line,
                    params: params(header, line, true)?,
                    body: Vec::new(),
                },
            ));
        } else if s == "}" {
            let (name, def) = open
                .take()
                .ok_or_else(|| err(Syntax, line, "unexpected }"))?;
            defs.insert(name, def);
        } else if let Some((_, def)) = &mut open {
            def.body.push((line, s))
        } else {
            top.push((line, s))
        }
    }
    if let Some((_, def)) = open {
        return Err(err(Syntax, def.line, "unclosed block"));
    }
    if defs.is_empty() {
        return compile_with(source, options);
    }
    let mut run = Expansion {
        defs: &defs,
        remaining: max.saturating_mul(3),
        stack: vec![],
        used: HashSet::new(),
        instances: HashSet::new(),
        exposed: HashMap::new(),
        rows: vec![],
    };
    run.walk(&top, "", Point::default(), &[])?;
    if let Some(line) = defs
        .iter()
        .filter_map(|(n, d)| (!run.used.contains(*n)).then_some(d.line))
        .min()
    {
        return Err(err(Syntax, line, "unused block"));
    }
    scratch.clear();
    lines_buf.clear();
    for (line, s) in &run.rows {
        let mut rest = s.as_str();
        if annotations::leads(s) {
            let r = annotations::scan(s, *line)?;
            let (from, to) = (run.resolve(r.from, *line)?, run.resolve(r.to, *line)?);
            let size = r.lead.len() + from.len() + to.len() + r.tail.len() + 7;
            if scratch.len().saturating_add(size) > max.saturating_mul(3) {
                return Err(err(Limit, *line, "expanded source limit"));
            }
            writeln!(scratch, "{} {from} -> {to} {}", r.lead, r.tail).unwrap();
        } else if word(&mut rest).contains('.')
            && !s.split_whitespace().next().unwrap_or("").contains(':')
        {
            let (a, b) = s
                .split_once("->")
                .ok_or_else(|| err(Syntax, *line, "expected wire"))?;
            let mut b = b.trim_start();
            let to = word(&mut b);
            let a = run.resolve(a.trim(), *line)?;
            let b_end = run.resolve(to, *line)?;
            if scratch
                .len()
                .saturating_add(a.len() + b_end.len() + b.len() + 6)
                > max.saturating_mul(3)
            {
                return Err(err(Limit, *line, "expanded source limit"));
            }
            writeln!(scratch, "{a} -> {b_end} {b}").unwrap();
        } else {
            let id = s
                .split_whitespace()
                .next()
                .and_then(|s| s.split_once(':'))
                .map(|(_, id)| id);
            if id.is_some_and(|n| run.instances.contains(n)) {
                return Err(err(Reference, *line, "component shadows block instance"));
            }
            scratch.push_str(s);
            scratch.push('\n');
        }
        lines_buf.push(*line)
    }
    parse::document(scratch, options, lines_buf)
}
fn params(mut raw: &str, line: usize, header: bool) -> Result<Vec<(&str, Option<&str>)>> {
    let mut out = vec![];
    if raw.is_empty() {
        return Ok(out);
    }
    raw = raw
        .strip_prefix('[')
        .and_then(|a| a.strip_suffix(']'))
        .ok_or_else(|| err(Syntax, line, "expected [parameters]"))?
        .trim();
    while !raw.is_empty() {
        let len = raw
            .find(|c: char| c == '=' || c.is_whitespace())
            .unwrap_or(raw.len());
        let (key, after) = raw.split_at(len);
        if !ident(key, false) || out.len() >= 64 || out.iter().any(|(k, _)| *k == key) {
            return Err(err(Syntax, line, "invalid block parameter"));
        }
        raw = after;
        let value = if let Some(v) = raw.strip_prefix('=') {
            raw = v;
            Some(if raw.starts_with('"') {
                quoted(&mut raw, line)?
            } else {
                word(&mut raw)
            })
        } else if header {
            None
        } else {
            return Err(err(Syntax, line, "missing parameter value"));
        };
        out.push((key, value));
        raw = raw.trim_start()
    }
    Ok(out)
}
type Row<'a> = (usize, &'a str);
struct Block<'a> {
    line: usize,
    params: Vec<(&'a str, Option<&'a str>)>,
    body: Vec<Row<'a>>,
}
struct Expansion<'a> {
    defs: &'a HashMap<&'a str, Block<'a>>,
    remaining: usize,
    stack: Vec<String>,
    used: HashSet<String>,
    instances: HashSet<String>,
    exposed: HashMap<String, String>,
    rows: Vec<(usize, String)>,
}
impl Expansion<'_> {
    fn charge(&mut self, size: usize, line: usize) -> Result<()> {
        self.remaining = self
            .remaining
            .checked_sub(size)
            .ok_or_else(|| err(Limit, line, "subcircuit expansion limit"))?;
        Ok(())
    }
    fn resolve<'a>(&'a self, mut name: &'a str, line: usize) -> Result<&'a str> {
        for _ in 0..=32 {
            let (id, _) = endpoint(name, line)?;
            if !self.instances.contains(id) {
                return Ok(name);
            }
            name = self
                .exposed
                .get(name)
                .ok_or_else(|| err(Reference, line, "unknown exposed terminal"))?;
        }
        Err(err(Limit, line, "too many nested terminals"))
    }
    fn walk(
        &mut self,
        rows: &[Row<'_>],
        prefix: &str,
        origin: Point,
        values: &[(&str, &str)],
    ) -> Result<()> {
        for &(line, raw) in rows {
            self.charge(raw.len() + prefix.len() + 1, line)?;
            let mut text = String::new();
            let mut s = raw;
            if !prefix.is_empty() {
                while let Some((before, tail)) = s.split_once("{{") {
                    let (key, after) = tail
                        .split_once("}}")
                        .ok_or_else(|| err(Syntax, line, "unclosed parameter"))?;
                    let v =
                        get(values, key).ok_or_else(|| err(Syntax, line, "unknown parameter"))?;
                    self.charge(v.len(), line)?;
                    text.push_str(before);
                    text.push_str(v);
                    s = after;
                }
                text.push_str(s);
                s = text.trim()
            }
            if annotations::leads(s) {
                let row = if prefix.is_empty() {
                    raw.into()
                } else {
                    let r = annotations::scan(s, line)?;
                    format!(
                        "{} {prefix}{} -> {prefix}{} {}",
                        r.lead, r.from, r.to, r.tail
                    )
                };
                self.rows.push((line, row));
                continue;
            }
            let head = word(&mut s);
            if head == "expose" {
                let (key, target) = s
                    .split_once('=')
                    .ok_or_else(|| err(Syntax, line, "expected terminal = endpoint"))?;
                let key = key.trim();
                let target = target.trim();
                endpoint(target, line)?;
                if prefix.is_empty()
                    || !ident(key, true)
                    || self
                        .exposed
                        .insert(
                            format!("{}.{key}", &prefix[..prefix.len() - 1]),
                            format!("{prefix}{target}"),
                        )
                        .is_some()
                {
                    return Err(err(Syntax, line, "invalid or duplicate exposure"));
                }
                continue;
            }
            let Some((kind, id)) = head.split_once(':') else {
                let (from, to) = if prefix.is_empty() {
                    raw
                } else {
                    text.as_str()
                }
                .split_once("->")
                .ok_or_else(|| err(Syntax, line, "expected wire or component"))?;
                self.rows.push((
                    line,
                    format!("{prefix}{} -> {prefix}{}", from.trim(), to.trim()),
                ));
                continue;
            };
            let id = format!("{prefix}{id}");
            if let Some(def) = self.defs.get(kind) {
                let Place::At(p) = placement(&mut s, line)? else {
                    return Err(err(Syntax, line, "place instance at coordinates"));
                };
                if self.stack.len() >= 32 {
                    return Err(err(Limit, line, "block nesting exceeds 32"));
                }
                if self.stack.iter().any(|n| n == kind)
                    || !ident(&id, false)
                    || !self.instances.insert(id.clone())
                {
                    return Err(err(Syntax, line, "recursive or duplicate instance"));
                }
                let mut given = params(s, line, false)?;
                let mut bound = vec![];
                for &(key, default) in &def.params {
                    let v = if let Some(i) = given.iter().position(|p| p.0 == key) {
                        given.swap_remove(i).1
                    } else {
                        default
                    };
                    bound.push((
                        key,
                        v.ok_or_else(|| err(Syntax, line, "required parameter missing"))?,
                    ))
                }
                if !given.is_empty() {
                    return Err(err(Syntax, line, "unknown instance parameter"));
                }
                self.used.insert(kind.into());
                self.stack.push(kind.into());
                self.walk(
                    &def.body,
                    &format!("{id}_"),
                    origin.offset(p.x, p.y),
                    &bound,
                )?;
                self.stack.pop();
                continue;
            }
            if prefix.is_empty() {
                self.rows.push((line, raw.into()));
                continue;
            }
            let mut out = format!("{kind}:{id}");
            if s.starts_with('"') {
                write!(out, " \"{}\"", quoted(&mut s, line)?).unwrap()
            }
            match placement(&mut s, line)? {
                Place::At(p) => write!(out, " at ({},{})", p.x + origin.x, p.y + origin.y).unwrap(),
                Place::Relative(rs) => {
                    for r in rs {
                        write!(
                            out,
                            " {} {}{prefix}{}",
                            r.kind,
                            if r.kind.starts_with("aligned-") {
                                "with "
                            } else {
                                ""
                            },
                            r.id
                        )
                        .unwrap();
                        if let Some(name) = r.port {
                            write!(out, ".{name}").unwrap()
                        }
                        if let Some(gap) = r.gap {
                            write!(out, " by {gap}").unwrap()
                        }
                        if let Some(at) = r.at {
                            write!(out, " at {at}").unwrap()
                        }
                    }
                }
                Place::Draft => {}
            }
            write!(out, " {s}").unwrap();
            self.rows.push((line, out))
        }
        Ok(())
    }
}
