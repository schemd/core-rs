#![warn(missing_docs)]
//! Zero-dependency KiCad 6/7/8/9 (`.kicad_sch`) schematic importer and KiCad
//! S-expression netlist (`.net`) exporter for [`schemd_core`].
//!
//! # Capabilities
//!
//! - **Import (`.kicad_sch` → `schemd`):** Parses KiCad S-expression schematics
//!   including embedded `lib_symbols`, pin transforms (rotation and mirroring),
//!   wires, T-junctions, labels, global labels, and power symbols. Maps standard
//!   `Device:*`, `power:*`, `Transistor_*`, `Amplifier_Operational:*`, `Switch:*`,
//!   and `Simulation_SPICE:*` symbols to native `schemd` primitives, and arbitrary
//!   multi-pin symbols to `ic` blocks with side-grouped pins. Verifies topological
//!   netlist equivalence against `schemd_core` by default.
//! - **Export (`schemd` → KiCad `.net`):** Emits KiCad S-expression netlists
//!   (`(export (version "E") ...)`) from any compiled [`schemd_core::Document`] or
//!   `schemd` DSL source.
//!
//! # Quick start
//!
//! ```
//! let kicad = r##"(kicad_sch (version 20231120)
//!   (lib_symbols
//!     (symbol "Device:R"
//!       (symbol "R_1_1"
//!         (pin passive line (at 0 3.81 270) (length 1.27) (name "~") (number "1"))
//!         (pin passive line (at 0 -3.81 90) (length 1.27) (name "~") (number "2"))
//!       )
//!     )
//!     (symbol "power:GND" (power)
//!       (symbol "GND_1_1"
//!         (pin power_in line (at 0 0 90) (length 0) (name "GND") (number "1"))
//!       )
//!     )
//!   )
//!   (symbol (lib_id "Device:R") (at 50 50 0) (unit 1)
//!     (property "Reference" "R1") (property "Value" "10k"))
//!   (symbol (lib_id "power:GND") (at 50 60 0) (unit 1)
//!     (property "Reference" "#PWR1") (property "Value" "GND"))
//!   (wire (pts (xy 50 53.81) (xy 50 60)))
//! )"##;
//!
//! let imported = schemd_kicad::import_kicad_sch(kicad, &Default::default())?;
//! assert!(imported.verified);
//! assert!(imported.dsl.contains("resistor:R1"));
//! # Ok::<(), schemd_kicad::Error>(())
//! ```

mod convert;
mod netlist;
mod parse;
pub mod sexp;
mod spatial;

use std::fmt;

pub use convert::{export_kicad_netlist, export_kicad_netlist_document, import_kicad_sch};
pub use schemd_core::{SchematicAst, Standard};

/// Diagnostic severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// Non-fatal conversion warning or fallback.
    Warning,
    /// Fatal parse, conversion, or verification error.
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

/// Structured conversion diagnostic with source line and optional fix hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Severity (`Warning` or `Error`).
    pub severity: Severity,
    /// Machine-readable diagnostic code (e.g. `"unsupported-sheet"`).
    pub code: &'static str,
    /// One-based source line number (`0` when not bound to a line).
    pub line: usize,
    /// Human-readable message.
    pub message: String,
    /// Optional actionable hint.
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

/// Error returned by KiCad import or netlist export operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Underlying [`schemd_core`] compilation error.
    Schemd(schemd_core::Error),
    /// One or more KiCad parse, conversion, or verification errors.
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

/// Component placement strategy when importing a KiCad schematic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutMode {
    /// Preserve KiCad sheet coordinates (scaled to `schemd` user units,
    /// automatically expanding scale if needed to avoid body overlaps).
    #[default]
    Preserve,
    /// Omit explicit coordinates so `schemd-core`'s deterministic layout engine
    /// places every component automatically.
    Auto,
}

/// Options controlling KiCad `.kicad_sch` → `schemd` import.
#[derive(Debug, Clone)]
pub struct ImportOptions {
    /// When `true`, fail closed on hierarchical sub-sheets or unmapped symbols
    /// instead of falling back or warning.
    pub strict: bool,
    /// Coordinate placement strategy (`Preserve` or `Auto`).
    pub layout: LayoutMode,
    /// Base scale factor converting KiCad millimeters into `schemd` user units
    /// when `layout == LayoutMode::Preserve` (default `10.0`).
    pub scale: f64,
    /// Drafting standard to emit on the imported schematic (`Ieee` or `Iec`).
    pub standard: Standard,
    /// Override the imported schematic title (defaults to KiCad `title_block`).
    pub title: Option<String>,
    /// Compile the emitted `schemd` DSL with `schemd_core` and verify that its
    /// electrical connectivity matches the KiCad netlist (default `true`).
    pub verify_topology: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            strict: false,
            layout: LayoutMode::Preserve,
            scale: 10.0,
            standard: Standard::Ieee,
            title: None,
            verify_topology: true,
        }
    }
}

/// Result of importing a `.kicad_sch` schematic into `schemd`.
#[derive(Debug, Clone)]
pub struct ImportOutput {
    /// Canonical `schemd` DSL source text.
    pub dsl: String,
    /// Typed `schemd` AST.
    pub ast: SchematicAst,
    /// Non-fatal diagnostics collected during import.
    pub warnings: Vec<Diagnostic>,
    /// Whether the compiled `schemd` netlist was verified against the KiCad netlist.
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
        } else if ch == '~' {
            out.push_str("n_");
        } else if matches!(ch, '.' | '/' | ':' | ' ' | '#') {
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
