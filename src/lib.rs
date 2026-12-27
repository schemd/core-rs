#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]
//! Native Rust compiler for [schemd](https://github.com/schemd/core) diagrams with zero dependencies.
//!
//! Documents borrow their source text (including labels and identifiers), require no global state,
//! filesystem access, or JavaScript runtime, and match `@schemd/core` 1.10.1 across parsing,
//! layout, orthogonal routing, directed voltage and current references, netlist auditing, recovery,
//! and SVG rendering.
//!
//! # Quick start (DSL)
//!
//! ```
//! let diagram = schemd_core::compile(r#"resistor:R1 "10 k\Omega" at (120,120) #amber"#)?;
//! assert_eq!(diagram.components()[0].port("out").unwrap().point.x, 162.0);
//! # Ok::<(), schemd_core::Error>(())
//! ```
//!
//! # Typed AST & Builder
//!
//! ```
//! use schemd_core::{SchematicBuilder, SemanticColor, Standard};
//!
//! let mut compiler = schemd_core::Compiler::default();
//! let ast = SchematicBuilder::new()
//!     .title("Voltage divider")
//!     .standard(Standard::Iec)
//!     .resistor("R1", |c| c.label("10 k").at(120.0, 120.0).color(SemanticColor::Amber))
//!     .ground("G1", |c| c.below("R1", Some(90.0)).color(SemanticColor::Slate))
//!     .wire(("R1", "out"), ("G1", "in"), |w| w.ortho().color(SemanticColor::Amber))
//!     .build_ast();
//! let doc = compiler.compile_ast(&ast, Default::default())?;
//! assert_eq!(doc.components().len(), 2);
//! # Ok::<(), schemd_core::Error>(())
//! ```
use std::{borrow::Cow, fmt, str::FromStr};
mod annotations;
pub mod ast;
pub mod builder;
mod component;
mod diagnostics;
mod document;
mod edit;
pub use annotations::{Annotation, Mark, Quantity};
pub use ast::{
    AmplifierType, AnnotationDecl, AnnotationPosition, AnnotationSide, AnnotationStyle,
    CapacitorType, Color, ComponentDecl, ComponentKind, ConnectionDecl, DiodeType, Endpoint,
    GroundStyle, InductorType, LabelPosition, Marker, Orientation, Placement, PlacementKind,
    PlacementRelation, ResistorType, SchematicAst, SemanticColor, SignalKind, SourceType, Stroke,
    SubcircuitDecl, SubcircuitInstance, SwitchType, TransformerCore, TransformerDots,
    TransistorType, UmlRelation,
};
pub use builder::{
    ComponentBuilder, CurrentBuilder, InstanceBuilder, SchematicBuilder, SubcircuitBuilder,
    VoltageBuilder, WireBuilder,
};
pub use diagnostics::{AnnotationOverlap, LabelOverlap, Subcode, diagnose, render_diagnostics};
pub use edit::{Edit, patch_source};
mod describe;
mod math;
pub use describe::{Description, join_phrases};
pub use math::*;
mod expand;
pub use expand::Compiler;
mod draft;
mod fit;
mod format;
pub use format::{SNAPSHOT_VERSION, format_number, parse_color};
mod layout;
pub use layout::{Label, Place, Rect, Relation};
mod net;
mod parse;
#[cfg(feature = "svg")]
mod recover;
#[cfg(feature = "svg")]
mod render;
#[cfg(feature = "svg")]
pub use recover::*;
#[cfg(feature = "svg")]
mod shape;
#[cfg(feature = "svg")]
mod svg;
#[cfg(feature = "svg")]
pub use render::{Mode, RenderOptions};
#[cfg(feature = "svg")]
pub use svg::Palette;
#[rustfmt::skip]
mod generated;
use Code::{Geometry, Limit, Reference, Routing, Syntax, Topology, Unsupported};
use generated::VARIANTS;
pub use generated::schema;
pub use generated::{CONTRACT_SHA256, CORE_VERSION, KINDS};
pub use net::Finding;
pub use parse::parse_fence;

/// High-level diagnostic error category.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// Lexical or grammatical syntax error.
    Syntax,
    /// Invalid fence or component/wire option value.
    Option,
    /// Resource budget exceeded (see [`Limits`]).
    Limit,
    /// Unknown or duplicate identifier, component kind, or port.
    Reference,
    /// Electrical or bus topology error.
    Topology,
    /// Unresolvable or cyclic relative placement.
    Placement,
    /// Overlapping bodies, out-of-bounds geometry, or invalid dimensions.
    Geometry,
    /// Unroutable wire or illegal wire crossing.
    Routing,
    /// Unsupported feature in the current entry point.
    Unsupported,
}
/// Structured compiler diagnostic with source location, subcode, and optional fix hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// High-level error category.
    pub code: Code,
    /// Fine-grained diagnostic subcode matching `@schemd/core/diagnostics`.
    pub subcode: Subcode,
    /// One-based source line number (`0` when not bound to a line).
    pub line: usize,
    /// Optional one-based starting column in `line`.
    pub column: Option<usize>,
    /// Optional one-based exclusive ending column in `line`.
    pub end_column: Option<usize>,
    /// Human-readable diagnostic message.
    pub message: Cow<'static, str>,
    /// Optional actionable suggestion (such as typo corrections or valid ports).
    pub hint: Option<Cow<'static, str>>,
}
fn err(code: Code, line: usize, message: impl Into<Cow<'static, str>>) -> Error {
    Error::new(code, line, message)
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(col) = self.column {
            write!(
                f,
                "line {}:{} ({}/{}) {}",
                self.line,
                col,
                self.code.as_str(),
                self.subcode.as_str(),
                self.message
            )
        } else {
            write!(
                f,
                "line {} ({}/{}) {}",
                self.line,
                self.code.as_str(),
                self.subcode.as_str(),
                self.message
            )
        }
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;

/// Symbol drafting standard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Standard {
    /// IEEE / ANSI symbol shapes.
    Ieee,
    /// IEC 60617 symbol shapes (resistors, logic gates, fixed inductors).
    Iec,
}
impl Standard {
    /// Canonical DSL string spelling (`"ieee"` or `"iec"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ieee => "ieee",
            Self::Iec => "iec",
        }
    }
}
impl fmt::Display for Standard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
impl FromStr for Standard {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "ieee" => Ok(Self::Ieee),
            "iec" => Ok(Self::Iec),
            _ => Err(err(Code::Option, 0, format!("unknown standard '{s}'"))
                .with_subcode(Subcode::MalformedOption)),
        }
    }
}
impl TryFrom<&str> for Standard {
    type Error = Error;
    fn try_from(s: &str) -> Result<Self> {
        Self::from_str(s)
    }
}

/// Component label visibility mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Labels {
    /// Show both component identifier and value label.
    Both,
    /// Show only the component identifier.
    Id,
    /// Show only the value label.
    Value,
    /// Suppress component labels.
    None,
}
impl Labels {
    /// Canonical DSL string spelling (`"both"`, `"id"`, `"value"`, or `"none"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Both => "both",
            Self::Id => "id",
            Self::Value => "value",
            Self::None => "none",
        }
    }
}
impl fmt::Display for Labels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
impl FromStr for Labels {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "both" => Ok(Self::Both),
            "id" => Ok(Self::Id),
            "value" => Ok(Self::Value),
            "none" => Ok(Self::None),
            _ => Err(err(Code::Option, 0, format!("unknown labels mode '{s}'"))
                .with_subcode(Subcode::MalformedOption)),
        }
    }
}
impl TryFrom<&str> for Labels {
    type Error = Error;
    fn try_from(s: &str) -> Result<Self> {
        Self::from_str(s)
    }
}

/// Per-compile budgets. Work bounds the number of geometric comparisons.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Maximum UTF-16 code units permitted in the input source.
    pub source_characters: usize,
    /// Maximum component declarations.
    pub components: usize,
    /// Maximum wire/relation connections.
    pub connections: usize,
    /// Maximum depth of chained relative placements or subcircuit nesting.
    pub placement_depth: usize,
    /// Maximum serialized SVG output size in bytes.
    pub svg_output_bytes: usize,
    /// Maximum geometric/routing work iterations.
    pub work: usize,
    /// Maximum orthogonal wire crossings/bridges.
    pub wire_crossings: usize,
    /// Maximum total component terminals.
    pub terminals: usize,
    /// Maximum directed voltage and current references.
    pub annotations: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            source_characters: 16_777_216,
            components: 100_000,
            connections: 200_000,
            placement_depth: 64,
            svg_output_bytes: 268_435_456,
            work: 10_000_000,
            wire_crossings: 32_768,
            terminals: 1_000_000,
            annotations: 512,
        }
    }
}
/// Sheet-level compilation options parsed from a fence or constructed directly.
#[derive(Debug, Clone, Copy)]
pub struct Options<'a> {
    /// Accessible `<title>` text for the schematic.
    pub title: &'a str,
    /// Optional fixed sheet dimensions `(width, height)`.
    pub bounds: Option<(u32, u32)>,
    /// Drafting standard (`ieee` or `iec`).
    pub standard: Standard,
    /// Component label visibility mode.
    pub labels: Labels,
    /// Per-compile resource limits.
    pub limits: Limits,
}
impl Default for Options<'_> {
    fn default() -> Self {
        Self {
            title: "Engineering schematic",
            bounds: None,
            standard: Standard::Ieee,
            labels: Labels::Both,
            limits: Limits::default(),
        }
    }
}
/// Two-dimensional point or vector in schematic user units.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point {
    /// Horizontal coordinate.
    pub x: f64,
    /// Vertical coordinate.
    pub y: f64,
}
impl Point {
    /// Rotate this point clockwise by `t` quarter turns (`t % 4`).
    #[must_use]
    pub fn rotate(self, t: u8) -> Self {
        let Self { x, y } = self;
        match t % 4 {
            1 => Self { x: -y, y: x },
            2 => Self { x: -x, y: -y },
            3 => Self { x: y, y: -x },
            _ => self,
        }
    }
    fn offset(self, x: f64, y: f64) -> Self {
        Self {
            x: self.x + x,
            y: self.y + y,
        }
    }
}
/// Resolved schematic viewBox bounds in user units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sheet {
    /// Minimum X coordinate.
    pub x: f64,
    /// Minimum Y coordinate.
    pub y: f64,
    /// Sheet width.
    pub width: f64,
    /// Sheet height.
    pub height: f64,
}
/// Component domain family.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Analog and power electrical symbols.
    Electrical,
    /// Digital logic gates, sequential blocks, and buses.
    Digital,
    /// Quantum gates, state preparation, and measurement.
    Quantum,
    /// UML class, component, sequence, activity, and state elements.
    Uml,
}
/// Validation rule for a component option in [`Schema`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy)]
pub enum Rule {
    /// One of a fixed set of string literals.
    Enum(&'static [&'static str]),
    /// Integer within `[min, max]` (with optional power-of-two flag).
    Range(u16, u16, bool),
    /// Pipe-separated row text with `(max_rows, max_chars_per_row)`.
    Rows(usize, usize),
    /// Free text with `(min_chars, max_chars)`.
    Text(usize, usize),
    /// Comma-separated custom IC pin list with maximum pin count.
    Pins(usize),
}
/// Static schema metadata describing a component kind and its allowed options.
#[derive(Debug)]
pub struct Schema {
    /// Canonical kind name (e.g. `"resistor"`).
    pub kind: &'static str,
    /// Component domain family.
    pub family: Family,
    /// Allowed `(option_name, rule, default_value)` entries.
    pub options: &'static [(&'static str, Rule, &'static str)],
    start: usize,
    end: usize,
}
impl Schema {
    /// Per-`type` allowed enum subsets (matching `valuesByType` in `@schemd/core`).
    #[must_use]
    pub fn values_by_type(
        &self,
        option: &str,
    ) -> &'static [(&'static str, &'static [&'static str])] {
        if self.kind == "inductor" && option == "standard" {
            &[("coupled", &["ieee"]), ("transformer", &["ieee"])]
        } else {
            &[]
        }
    }
}
#[derive(Clone, Copy, Debug)]
struct Pin<'a>(&'a str, i32, i32, i8, i8);
struct Variant {
    when: &'static [(&'static str, &'static str)],
    size: (i32, i32),
    pins: &'static [Pin<'static>],
    aliases: &'static [(&'static str, &'static str)],
    extra: &'static [Pin<'static>],
}
const fn variant(
    when: &'static [(&'static str, &'static str)],
    size: (i32, i32),
    pins: &'static [Pin<'static>],
    aliases: &'static [(&'static str, &'static str)],
    extra: &'static [Pin<'static>],
) -> Variant {
    Variant {
        when,
        size,
        pins,
        aliases,
        extra,
    }
}
type Attrs<'a> = Vec<(&'a str, &'a str)>;
fn get<'a>(attrs: &[(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    attrs.iter().find(|x| x.0 == key).map(|x| x.1)
}

/// Resolved port location and outward unit normal on a placed component.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Port<'a> {
    /// Canonical port name.
    pub name: &'a str,
    /// Absolute coordinates of the port terminal.
    pub point: Point,
    /// Outward unit direction vector for wire escape.
    pub normal: Point,
}
/// Compiled, placed component in a [`Document`].
#[derive(Debug)]
pub struct Component<'a> {
    /// Component identifier.
    pub id: &'a str,
    /// Canonical component kind string.
    pub kind: &'static str,
    /// Component domain family.
    pub family: Family,
    /// Display label text (empty if none was supplied).
    pub label: &'a str,
    /// One-based source line where the component was declared.
    pub line: usize,
    /// Resolved component center coordinates.
    pub center: Point,
    /// Resolved semantic token, alias, or CSS color string.
    pub color: &'a str,
    attrs: Attrs<'a>,
    defaults: &'static [(&'static str, Rule, &'static str)],
    variant: usize,
    pins: Cow<'a, [Pin<'a>]>,
    half: Point,
    fitted: bool,
    turn: u8,
    labels: Labels,
}
/// Indexed `(component, port)` endpoint on a wire or net.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Terminal<'a> {
    /// Index into [`Document::components`].
    pub component: usize,
    /// Canonical port name on that component.
    pub port: &'a str,
}
/// Wire routing geometry mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Curve {
    /// Straight line segment.
    Line,
    /// Manhattan orthogonal route with obstacle avoidance and bridges.
    Ortho,
    /// Cubic Bézier curve.
    Bezier,
}
impl Curve {
    /// Canonical DSL string spelling (`"line"`, `"ortho"`, or `"bezier"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Ortho => "ortho",
            Self::Bezier => "bezier",
        }
    }
}
impl fmt::Display for Curve {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
impl FromStr for Curve {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "line" => Ok(Self::Line),
            "ortho" => Ok(Self::Ortho),
            "bezier" => Ok(Self::Bezier),
            _ => Err(err(Code::Option, 0, format!("unknown curve '{s}'"))
                .with_subcode(Subcode::MalformedOption)),
        }
    }
}
impl TryFrom<&str> for Curve {
    type Error = Error;
    fn try_from(s: &str) -> Result<Self> {
        Self::from_str(s)
    }
}
/// End of a wire that joins an existing trunk segment on the same net.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Branch {
    /// Wire starts on an existing trunk segment.
    Start,
    /// Wire terminates on an existing trunk segment.
    End,
}
/// Compiled, routed wire or UML relation in a [`Document`].
#[derive(Debug)]
pub struct Wire<'a> {
    ordinal: usize,
    /// Source terminal.
    pub from: Terminal<'a>,
    /// Target terminal.
    pub to: Terminal<'a>,
    /// One-based source line where this connection was declared.
    pub line: usize,
    /// Routing curve mode.
    pub curve: Curve,
    /// Whether either endpoint branches off a trunk.
    pub trunk: Option<Branch>,
    /// Stroke color token, alias, or CSS color.
    pub color: &'a str,
    /// Index into [`Document::nets`], if this wire belongs to a net.
    pub net: Option<usize>,
    /// Routed polyline vertices (or Bézier control points for [`Curve::Bezier`]).
    pub points: Vec<Point>,
    /// Segment index and centre for each bridge, in path order.
    pub bridges: Vec<(usize, Point)>,
    /// Solder-dot junction coordinates along this wire.
    pub joins: Vec<Point>,
    attrs: Attrs<'a>,
}
impl<'a> Wire<'a> {
    /// Look up a wire attribute value by key.
    #[must_use]
    pub fn option(&self, key: &str) -> Option<&'a str> {
        get(&self.attrs, key)
    }
}
/// Electrical, digital, or quantum net grouping connected terminals.
#[derive(Debug)]
pub struct Net<'a> {
    /// Explicit net name, if declared with `net=...`.
    pub name: Option<&'a str>,
    /// First one-based source line introducing this net.
    pub line: usize,
    /// Connected terminals in canonical order.
    pub terminals: Vec<Terminal<'a>>,
    /// Bus width (`1` for scalar nets).
    pub width: u16,
    /// Signal domain string (e.g. `"electrical"`, `"digital"`).
    pub signal: &'a str,
}
/// Validated model. Terminal and net indices are local to this document.
#[derive(Debug)]
pub struct Document<'a> {
    components: Vec<Component<'a>>,
    wires: Vec<Wire<'a>>,
    annotations: Vec<Annotation<'a>>,
    nets: Vec<Net<'a>>,
    /// Non-explicit placements retained for source inspection and formatting.
    pub placements: Vec<(usize, Place<'a>)>,
    sheet: Sheet,
    options: Options<'a>,
}
impl<'a> Document<'a> {
    /// All placed components in source order.
    #[must_use]
    pub fn components(&self) -> &[Component<'a>] {
        &self.components
    }
    /// All routed wires and relations in source order.
    #[must_use]
    pub fn wires(&self) -> &[Wire<'a>] {
        &self.wires
    }
    /// All directed voltage and current references in source order.
    #[must_use]
    pub fn annotations(&self) -> &[Annotation<'a>] {
        &self.annotations
    }
    /// Wired nets in source order. Each UML relation has its own unnamed net.
    #[must_use]
    pub fn nets(&self) -> &[Net<'a>] {
        &self.nets
    }
    /// Resolved bounding sheet (`viewBox`).
    #[must_use]
    pub fn sheet(&self) -> Sheet {
        self.sheet
    }
    /// Accessible title configured for this document.
    #[must_use]
    pub fn title(&self) -> &'a str {
        self.options.title
    }
}
/// Compile a flat diagram, borrowing the source. For reusable blocks use [`Compiler::compile`].
pub fn compile(source: &str) -> Result<Document<'_>> {
    compile_with(source, Options::default())
}
/// Compile with explicit sheet options and resource limits, without block expansion.
pub fn compile_with<'a>(source: &'a str, options: Options<'a>) -> Result<Document<'a>> {
    parse::document(source, options, &[])
}
