#![warn(missing_docs)]
//! Zero-dependency SPICE netlist export and structural import for
//! [`schemd_core`].
//!
//! # Capabilities
//!
//! - **Export (`schemd` → SPICE):** Converts any compiled [`schemd_core::Document`]
//!   or DSL source into a deterministic ngspice / LTspice netlist with ground
//!   unification to node `0`, engineering-value extraction from display labels,
//!   coupled transformers, controlled sources, behavioral op-amp macros, and
//!   minimal `.model` cards.
//! - **Import (SPICE → `schemd`):** Parses structural SPICE netlists (`R`, `C`,
//!   `L`, `K`, `D`, `Q`, `M`, `J`, `V`, `I`, `E`, `G`, `X`, `.subckt`, `.model`)
//!   into typed [`schemd_core::SchematicAst`] and canonical `schemd` DSL, with
//!   optional netlist-equivalence verification against `schemd_core`.
//!
//! # Node names
//!
//! SPICE ignores case in node and device names, and reads `gnd` as the reference
//! node `0`. The exporter compares names the same way, so two different nets
//! never share a node: the first net keeps its name and a later one gets a
//! numeric suffix (nets `MID` and `mid` become `MID` and `mid_2`). Device
//! references such as `R1` and `r1` are kept apart in the same way.
//!
//! A net named `GND` (in any case) follows the ground symbols in the drawing:
//!
//! - With a wired ground symbol elsewhere, the symbol's net is node `0` and the net
//!   named `GND` is a different net, so it is exported as `GND_2`.
//! - With no ground symbol, the net keeps the name `GND`, which makes it the
//!   reference node `0` of the circuit. Rail supplies and other cards that refer
//!   to node `0` are then connected to it. Only one net can take this role; any
//!   other net whose name also reads as `gnd` gets a suffix.
//!
//! [`ExportOutput::node_map`] gives the name assigned to each net.
//!
//! # Quick start
//!
//! ```
//! let src = r#"
//! source:V1 "5 V" at (100, 120) #blue [type=voltage-dc]
//! resistor:R1 "10 k\Omega" at (240, 120) #amber
//! capacitor:C1 "100 nF" at (380, 120) #cyan
//! ground:G1 at (240, 240) #slate
//! V1.positive -> R1.in #amber [ortho]
//! R1.out -> C1.in #amber [ortho net=vout]
//! C1.out -> G1.in #slate [ortho]
//! V1.negative -> G1.in #slate [ortho]
//! "#;
//!
//! let exported = schemd_spice::export_source(src, &Default::default())?;
//! assert!(exported.netlist.contains("R1 "));
//! assert!(exported.netlist.contains("10k"));
//!
//! let imported = schemd_spice::import_spice(&exported.netlist, &Default::default())?;
//! assert!(imported.verified);
//! # Ok::<(), schemd_spice::Error>(())
//! ```

mod export;
mod import;
pub mod value;

use std::collections::BTreeMap;
use std::fmt;

pub use export::{export_document, export_source};
pub use import::import_spice;
pub use schemd_core::SchematicAst;

/// Diagnostic severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// Non-fatal conversion note or fallback applied in best-effort mode.
    Warning,
    /// Fatal conversion or parse error.
    Error,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Warning => f.write_str("warning"),
            Self::Error => f.write_str("error"),
        }
    }
}

/// Structured conversion diagnostic with source line and optional hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Severity (`Warning` or `Error`).
    pub severity: Severity,
    /// Machine-readable diagnostic code (e.g. `"unsupported-kind"`).
    pub code: &'static str,
    /// One-based source line number (`0` when not bound to a line).
    pub line: usize,
    /// Human-readable diagnostic explanation.
    pub message: String,
    /// Optional actionable suggestion.
    pub hint: Option<String>,
}

impl Diagnostic {
    pub(crate) fn warning(code: &'static str, line: usize, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            code,
            line,
            message: message.into(),
            hint: None,
        }
    }

    pub(crate) fn error(code: &'static str, line: usize, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            code,
            line,
            message: message.into(),
            hint: None,
        }
    }

    pub(crate) fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line > 0 {
            write!(
                f,
                "{}[{}] line {}: {}",
                self.severity, self.code, self.line, self.message
            )?;
        } else {
            write!(f, "{}[{}]: {}", self.severity, self.code, self.message)?;
        }
        if let Some(hint) = &self.hint {
            write!(f, " (hint: {hint})")?;
        }
        Ok(())
    }
}

/// Error returned by SPICE export or import operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Underlying [`schemd_core`] compilation error.
    Schemd(schemd_core::Error),
    /// One or more SPICE conversion or parse errors.
    Diagnostics(Vec<Diagnostic>),
}

impl From<schemd_core::Error> for Error {
    fn from(err: schemd_core::Error) -> Self {
        Self::Schemd(err)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Schemd(err) => write!(f, "schemd error: {err}"),
            Self::Diagnostics(diags) => {
                for (i, d) in diags.iter().enumerate() {
                    if i > 0 {
                        writeln!(f)?;
                    }
                    write!(f, "{d}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Schemd(err) => Some(err),
            Self::Diagnostics(_) => None,
        }
    }
}

/// Target SPICE simulator syntax dialect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpiceDialect {
    /// Standard SPICE3 / ngspice syntax (default).
    #[default]
    NgSpice,
    /// LTspice-friendly syntax.
    LtSpice,
}

/// Options controlling `schemd` → SPICE netlist export.
#[derive(Debug, Clone)]
pub struct ExportOptions {
    /// When `true`, fail closed on unsupported component kinds, missing
    /// electrical values, units that do not fit the part, or floating pins
    /// instead of emitting warnings and defaults.
    pub strict: bool,
    /// Target SPICE simulator dialect.
    pub dialect: SpiceDialect,
    /// Override the SPICE title line (defaults to `doc.title()`).
    pub title: Option<String>,
    /// Emit minimal `.model` and `.subckt` cards for referenced semiconductor
    /// and op-amp devices (default `true`).
    pub include_models: bool,
    /// Open-loop voltage gain used for the behavioral op-amp macro (default `1e5`).
    pub default_opamp_gain: f64,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            strict: false,
            dialect: SpiceDialect::NgSpice,
            title: None,
            include_models: true,
            default_opamp_gain: 1e5,
        }
    }
}

/// Result of exporting a `schemd` document to a SPICE netlist.
#[derive(Debug, Clone)]
pub struct ExportOutput {
    /// Generated SPICE netlist text.
    pub netlist: String,
    /// Non-fatal diagnostics collected during export.
    pub warnings: Vec<Diagnostic>,
    /// Mapping from `Document::nets()` index to assigned SPICE node name.
    pub node_map: BTreeMap<usize, String>,
}

/// Options controlling SPICE → `schemd` import.
#[derive(Debug, Clone)]
pub struct ImportOptions {
    /// When `true`, fail closed on unsupported SPICE elements and on every other
    /// reported loss of circuit information (waveform settings, initial
    /// conditions, device parameters, unresolved values, `.ic` or `.include`
    /// directives, ...) instead of warning. That includes a part on line 1, which
    /// SPICE reads as the title. A numeric `.param` that was written
    /// into the values stays a warning.
    pub strict: bool,
    /// Override the imported schematic title (defaults to the SPICE title line).
    pub title: Option<String>,
    /// Compile the generated `schemd` DSL with `schemd_core` and verify that
    /// its electrical netlist connectivity matches the input SPICE netlist
    /// (default `true`).
    pub verify_topology: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            strict: false,
            title: None,
            verify_topology: true,
        }
    }
}

/// Result of importing a SPICE netlist into `schemd`.
#[derive(Debug, Clone)]
pub struct ImportOutput {
    /// Canonical `schemd` DSL source text.
    pub dsl: String,
    /// Typed `schemd` AST.
    pub ast: SchematicAst,
    /// Non-fatal diagnostics collected during import.
    pub warnings: Vec<Diagnostic>,
    /// Whether the compiled `schemd` netlist was verified against the SPICE netlist.
    pub verified: bool,
}

/// Sanitize a raw identifier into a valid `schemd` identifier
/// (`[A-Za-z][A-Za-z0-9_-]*`, max 64 chars).
pub(crate) fn sanitize_schemd_ident(raw: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(64) + prefix.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else if ch == '+' {
            out.push_str("_p");
        } else if ch == '.' || ch == '/' || ch == ':' || ch == ' ' {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    let mut res = if trimmed.is_empty() {
        prefix.to_owned()
    } else if !trimmed.as_bytes()[0].is_ascii_alphabetic() {
        format!("{prefix}{trimmed}")
    } else {
        trimmed.to_owned()
    };
    if res.len() > 64 {
        res.truncate(64);
    }
    res
}

/// Identity of a SPICE node name: two names denote the same node exactly when
/// their canonical forms are equal. SPICE ignores ASCII case and reads `gnd` as
/// the reference node `0`.
pub(crate) fn canonical_spice_node(raw: &str) -> String {
    let t = raw.trim();
    if t == "0" || t.eq_ignore_ascii_case("gnd") {
        "0".to_owned()
    } else {
        t.to_ascii_lowercase()
    }
}

/// Sanitize a raw identifier into a valid SPICE token (no whitespace or control chars).
pub(crate) fn sanitize_spice_token(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '$') {
            out.push(ch);
        } else if ch == '+' {
            out.push('P');
        } else if ch == ' ' || ch == '/' || ch == ':' {
            out.push('_');
        }
    }
    if out.is_empty() {
        fallback.to_owned()
    } else {
        out
    }
}

// The value is the next suffix to try for a spelling. Keys are never removed,
// so this skips no available names, even when an explicit "X_2" precedes "X".
type Names = std::collections::HashMap<String, usize>;

fn unique(base: String, names: &mut Names, fold_case: bool) -> String {
    let key = if fold_case {
        base.to_ascii_lowercase()
    } else {
        base.clone()
    };
    let Some(mut n) = names.get(&key).copied() else {
        names.insert(key, 2);
        return base;
    };
    loop {
        let candidate = format!("{key}_{n}");
        if !names.contains_key(&candidate) {
            *names.get_mut(&key).unwrap() = n + 1;
            names.insert(candidate, 2);
            return format!("{base}_{n}");
        }
        n += 1;
    }
}
