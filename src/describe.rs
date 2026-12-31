use super::*;

/// Natural-language summary of a [`Document`].
#[derive(Debug, PartialEq, Eq)]
pub struct Description {
    /// Summary sentence.
    pub headline: String,
    /// Component inventory sentence.
    pub inventory: String,
    /// Per-net connection sentences.
    pub connections: Vec<String>,
    /// Directed reference sentences.
    pub annotations: Vec<String>,
    /// Full prose description.
    pub text: String,
    /// Distinct signal domains.
    pub domains: Vec<String>,
    /// Component count.
    pub components: usize,
    /// Net count.
    pub nets: usize,
    /// Wire count.
    pub wires: usize,
}
fn count(n: usize) -> String {
    [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ]
    .get(n)
    .map_or_else(|| n.to_string(), |s| s.to_string())
}
/// Join English phrases with Oxford-comma formatting (`"a, b, and c"`).
#[must_use]
pub fn join_phrases(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., b] => format!("{}, and {b}", rest.join(", ")),
    }
}
fn noun(k: &str) -> String {
    match k {
        "ic" => "integrated circuit",
        "qgate" => "quantum gate",
        "cnot" => "CNOT gate",
        "hadamard" => "Hadamard gate",
        "prepare" => "state preparation",
        "measure" => "measurement",
        "mux" => "multiplexer",
        "and" | "or" | "xor" | "nand" | "nor" | "not" | "xnor" => {
            return format!("{} gate", k.to_uppercase());
        }
        _ => return k.replace('-', " "),
    }
    .into()
}
fn plural(n: &str) -> String {
    if n.ends_with(['s', 'x', 'z']) || n.ends_with("ch") || n.ends_with("sh") {
        format!("{n}es")
    } else if let Some(stem) = n
        .strip_suffix('y')
        .filter(|v| !v.ends_with(['a', 'e', 'i', 'o', 'u']))
    {
        format!("{stem}ies")
    } else {
        format!("{n}s")
    }
}
impl Document<'_> {
    /// Generate a deterministic natural-language [`Description`] of this schematic.
    #[must_use]
    pub fn describe(&self) -> Description {
        let mut domains = self
            .nets
            .iter()
            .map(|n| n.signal.to_owned())
            .collect::<Vec<_>>();
        math::sort_slice(&mut domains, Ord::cmp);
        domains.dedup();
        let signals = if domains.is_empty() {
            "no wired signals".into()
        } else {
            format!("{} signals", join_phrases(&domains))
        };
        let counted = |n, k| format!("{} {k}{}", count(n), if n == 1 { "" } else { "s" });
        let components = self.components.len();
        let nets = self.nets.len();
        let mut headline = format!(
            "{} joined by {}, carrying {signals}.",
            counted(components, "component"),
            counted(nets, "net")
        );
        headline[..1].make_ascii_uppercase();
        let mut groups = Vec::<(&str, Vec<String>)>::new();
        for c in &self.components {
            let v = math_label_text(c.label);
            let v = v.trim();
            let name = if v.is_empty() || v == c.id {
                c.id.into()
            } else {
                format!("{} ({v})", c.id)
            };
            if let Some((_, names)) = groups.iter_mut().find(|g| g.0 == c.kind) {
                names.push(name)
            } else {
                groups.push((c.kind, vec![name]))
            }
        }
        let parts = groups
            .iter()
            .map(|(k, names)| {
                if names.len() == 1 {
                    format!("one {} {}", noun(k), names[0])
                } else {
                    format!(
                        "{} {} ({})",
                        count(names.len()),
                        plural(&noun(k)),
                        names.join(", ")
                    )
                }
            })
            .collect::<Vec<_>>();
        let inventory = format!("It contains {}.", join_phrases(&parts));
        let connections = self
            .nets
            .iter()
            .map(|n| {
                let title = n
                    .name
                    .map_or_else(|| "An unnamed net".into(), |s| format!("Net {s}"));
                let names = n
                    .terminals
                    .iter()
                    .map(|&t| self.endpoint(t))
                    .collect::<Vec<_>>();
                format!("{title} ties {}.", join_phrases(&names))
            })
            .collect::<Vec<_>>();
        let annotations = self
            .annotations
            .iter()
            .map(|a| {
                let (from, to) = (self.endpoint(a.from), self.endpoint(a.to));
                let name = match a.label {
                    "" => String::new(),
                    s => format!(" {}", math_label_text(s)),
                };
                match a.quantity {
                    Quantity::Voltage(_) => {
                        format!("Voltage{name} is positive at {from} and negative at {to}.")
                    }
                    Quantity::Current(_) => format!("Current{name} points from {from} to {to}."),
                }
            })
            .collect::<Vec<_>>();
        let text = [&headline, &inventory]
            .into_iter()
            .chain(connections.iter())
            .chain(annotations.iter())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" ");
        Description {
            headline,
            inventory,
            connections,
            annotations,
            text,
            domains,
            components,
            nets,
            wires: self.wires.len(),
        }
    }
}
