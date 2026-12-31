#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]
//! Zero-dependency Rust compiler for [schemd](https://github.com/schemd/core) diagrams matching `@schemd/core` 1.11.0.
//!
//! ```
//! let diagram = schemd_core::compile(r#"resistor:R1 "10 k\Omega" at (120,120) #amber"#)?;
//! assert_eq!(diagram.components()[0].port("out").unwrap().point.x, 162.0);
//! # Ok::<(), schemd_core::Error>(())
//! ```
use std::{borrow::Cow, fmt, str::FromStr};

macro_rules! w {
    ($o:expr, $($t:tt)*) => {{
        let _ = fmt::Write::write_fmt($o, format_args!($($t)*));
    }};
}

#[derive(Default)]
pub(crate) struct FastHasher(u64);
impl std::hash::Hasher for FastHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517cc1b727220a95);
        }
        self.0 = h;
    }
    fn write_usize(&mut self, i: usize) {
        self.0 = (self.0.rotate_left(5) ^ i as u64).wrapping_mul(0x517cc1b727220a95);
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517cc1b727220a95);
    }
}
pub(crate) type FastMap<K, V> =
    std::collections::HashMap<K, V, std::hash::BuildHasherDefault<FastHasher>>;
pub(crate) type FastSet<K> =
    std::collections::HashSet<K, std::hash::BuildHasherDefault<FastHasher>>;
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

/// Diagnostic error category.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// Syntax error.
    Syntax,
    /// Invalid option value.
    Option,
    /// Resource limit exceeded.
    Limit,
    /// Unknown or duplicate identifier or port.
    Reference,
    /// Topology error.
    Topology,
    /// Invalid or cyclic placement.
    Placement,
    /// Geometry or bounds error.
    Geometry,
    /// Wire routing error.
    Routing,
    /// Unsupported feature.
    Unsupported,
}
/// Structured compiler diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// Error category.
    pub code: Code,
    /// Fine-grained subcode.
    pub subcode: Subcode,
    /// One-based source line (`0` if unbound).
    pub line: usize,
    /// One-based start column.
    pub column: Option<usize>,
    /// One-based exclusive end column.
    pub end_column: Option<usize>,
    /// Diagnostic message.
    pub message: Cow<'static, str>,
    /// Optional fix hint.
    pub hint: Option<Cow<'static, str>>,
}
fn err(code: Code, line: usize, message: impl Into<Cow<'static, str>>) -> Error {
    Error::new(code, line, message)
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}", self.line)?;
        if let Some(col) = self.column {
            write!(f, ":{col}")?;
        }
        write!(f, " ({}/{}) {}", self.code, self.subcode, self.message)
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;

macro_rules! small_enum {
    ($(#[$m:meta])* pub enum $name:ident ($label:literal) { $($(#[$vm:meta])* $v:ident => $s:literal,)+ }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name { $($(#[$vm])* $v,)+ }
        impl $name {
            /// Canonical DSL string spelling.
            #[must_use]
            pub const fn as_str(self) -> &'static str { match self { $(Self::$v => $s,)+ } }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.as_str()) }
        }
        impl FromStr for $name {
            type Err = Error;
            fn from_str(s: &str) -> Result<Self> {
                match s {
                    $($s => Ok(Self::$v),)+
                    _ => Err(err(Code::Option, 0, format!("unknown {} '{s}'", $label)).with_subcode(Subcode::MalformedOption)),
                }
            }
        }
        impl TryFrom<&str> for $name {
            type Error = Error;
            fn try_from(s: &str) -> Result<Self> { Self::from_str(s) }
        }
    };
}

small_enum! {
    /// Symbol drafting standard.
    pub enum Standard ("standard") {
        /// IEEE / ANSI symbol shapes.
        Ieee => "ieee",
        /// IEC 60617 symbol shapes (resistors, logic gates, fixed inductors).
        Iec => "iec",
    }
}

small_enum! {
    /// Component label visibility mode.
    pub enum Labels ("labels mode") {
        /// Show both component identifier and value label.
        Both => "both",
        /// Show only the component identifier.
        Id => "id",
        /// Show only the value label.
        Value => "value",
        /// Suppress component labels.
        None => "none",
    }
}

/// Per-compile resource limits.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Max UTF-16 source length.
    pub source_characters: usize,
    /// Max components.
    pub components: usize,
    /// Max connections.
    pub connections: usize,
    /// Max placement/subcircuit nesting depth.
    pub placement_depth: usize,
    /// Max SVG output bytes.
    pub svg_output_bytes: usize,
    /// Max geometric/routing work iterations.
    pub work: usize,
    /// Max orthogonal wire crossings.
    pub wire_crossings: usize,
    /// Max total terminals.
    pub terminals: usize,
    /// Max directed references.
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
/// Sheet-level compilation options.
#[derive(Debug, Clone, Copy)]
pub struct Options<'a> {
    /// Accessible `<title>`.
    pub title: &'a str,
    /// Optional fixed `(width, height)`.
    pub bounds: Option<(u32, u32)>,
    /// Drafting standard.
    pub standard: Standard,
    /// Label visibility mode.
    pub labels: Labels,
    /// Resource limits.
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
    when: u8,
    size: (u8, u8),
    pins: u8,
    aliases: u8,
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
/// Compiled component in a [`Document`].
#[derive(Debug)]
pub struct Component<'a> {
    /// Component ID.
    pub id: &'a str,
    /// Canonical kind name.
    pub kind: &'static str,
    /// Domain family.
    pub family: Family,
    /// Display label.
    pub label: &'a str,
    /// Source line.
    pub line: usize,
    /// Center coordinates.
    pub center: Point,
    /// Color token, alias, or CSS color.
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
/// Indexed `(component, port)` endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Terminal<'a> {
    /// Component index.
    pub component: usize,
    /// Canonical port name.
    pub port: &'a str,
}
small_enum! {
    /// Wire routing geometry mode.
    pub enum Curve ("curve") {
        /// Straight line.
        Line => "line",
        /// Orthogonal route with bridges.
        Ortho => "ortho",
        /// Cubic Bézier curve.
        Bezier => "bezier",
    }
}
/// End of a wire joining a trunk segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Branch {
    /// Starts on a trunk.
    Start,
    /// Ends on a trunk.
    End,
}
/// Compiled wire or UML relation in a [`Document`].
#[derive(Debug)]
pub struct Wire<'a> {
    ordinal: usize,
    /// Source terminal.
    pub from: Terminal<'a>,
    /// Target terminal.
    pub to: Terminal<'a>,
    /// Source line.
    pub line: usize,
    /// Curve mode.
    pub curve: Curve,
    /// Trunk branch end.
    pub trunk: Option<Branch>,
    /// Stroke color.
    pub color: &'a str,
    /// Net index.
    pub net: Option<usize>,
    /// Routed vertices or Bézier control points.
    pub points: Vec<Point>,
    /// Bridge `(segment, center)` pairs.
    pub bridges: Vec<(usize, Point)>,
    /// Junction coordinates.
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
