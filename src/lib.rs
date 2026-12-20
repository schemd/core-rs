//! Native schemd compiler. Documents borrow their source, including labels and IDs.
//! No global state, filesystem access or JavaScript runtime.
//! ```
//! let diagram = schemd_core::compile("resistor:R1 at (120,120) #amber")?;
//! assert_eq!(diagram.components()[0].port("out").unwrap().point.x,162.0);
//! # Ok::<(), schemd_core::Error>(())
//! ```
use std::{borrow::Cow, fmt};
pub mod ast;
pub mod builder;
mod component;
mod diagnostics;
mod document;
mod edit;
pub use ast::{
    AmplifierType, CapacitorType, Color, ComponentDecl, ComponentKind, ConnectionDecl, DiodeType,
    Endpoint, GroundStyle, InductorType, LabelPosition, Marker, Orientation, Placement,
    PlacementKind, PlacementRelation, ResistorType, SchematicAst, SemanticColor, SignalKind,
    SourceType, Stroke, SubcircuitDecl, SubcircuitInstance, SwitchType, TransformerCore,
    TransformerDots, TransistorType, UmlRelation,
};
pub use builder::{
    ComponentBuilder, InstanceBuilder, SchematicBuilder, SubcircuitBuilder, WireBuilder,
};
pub use diagnostics::{LabelOverlap, Subcode, diagnose, render_diagnostics};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    Syntax,
    Option,
    Limit,
    Reference,
    Topology,
    Placement,
    Geometry,
    Routing,
    Unsupported,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub code: Code,
    pub subcode: Subcode,
    pub line: usize,
    pub column: Option<usize>,
    pub end_column: Option<usize>,
    pub message: Cow<'static, str>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standard {
    Ieee,
    Iec,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Labels {
    Both,
    Id,
    Value,
    None,
}
/// Per-compile budgets. Work bounds the number of geometric comparisons.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub source_characters: usize,
    pub components: usize,
    pub connections: usize,
    pub placement_depth: usize,
    pub svg_output_bytes: usize,
    pub work: usize,
    pub wire_crossings: usize,
    pub terminals: usize,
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
        }
    }
}
#[derive(Debug, Clone, Copy)]
pub struct Options<'a> {
    pub title: &'a str,
    pub bounds: Option<(u32, u32)>,
    pub standard: Standard,
    pub labels: Labels,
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
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
impl Point {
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
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sheet {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Electrical,
    Digital,
    Quantum,
    Uml,
}
#[derive(Debug, Clone, Copy)]
pub enum Rule {
    Enum(&'static [&'static str]),
    Range(u16, u16, bool),
    Rows(usize, usize),
    Text(usize, usize),
    Pins(usize),
}
#[derive(Debug)]
pub struct Schema {
    pub kind: &'static str,
    pub family: Family,
    pub options: &'static [(&'static str, Rule, &'static str)],
    start: usize,
    end: usize,
}
impl Schema {
    /// Per-`type` allowed enum subsets (matching `@schemd/core@1.9.0` `valuesByType`).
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Port<'a> {
    pub name: &'a str,
    pub point: Point,
    pub normal: Point,
}
#[derive(Debug)]
pub struct Component<'a> {
    pub id: &'a str,
    pub kind: &'static str,
    pub family: Family,
    pub label: &'a str,
    pub line: usize,
    pub center: Point,
    pub color: &'a str,
    attrs: Attrs<'a>,
    defaults: &'static [(&'static str, Rule, &'static str)],
    variant: usize,
    pins: Cow<'a, [Pin<'a>]>,
    half: Point,
    turn: u8,
    labels: Labels,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Terminal<'a> {
    pub component: usize,
    pub port: &'a str,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    Line,
    Ortho,
    Bezier,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Branch {
    Start,
    End,
}
#[derive(Debug)]
pub struct Wire<'a> {
    ordinal: usize,
    pub from: Terminal<'a>,
    pub to: Terminal<'a>,
    pub line: usize,
    pub curve: Curve,
    pub trunk: Option<Branch>,
    pub color: &'a str,
    pub net: Option<usize>,
    pub points: Vec<Point>,
    /// Segment index and centre for each bridge, in path order.
    pub bridges: Vec<(usize, Point)>,
    pub joins: Vec<Point>,
    attrs: Attrs<'a>,
}
impl<'a> Wire<'a> {
    pub fn option(&self, key: &str) -> Option<&'a str> {
        get(&self.attrs, key)
    }
}
#[derive(Debug)]
pub struct Net<'a> {
    pub name: Option<&'a str>,
    pub line: usize,
    pub terminals: Vec<Terminal<'a>>,
    pub width: u16,
    pub signal: &'a str,
}
/// Validated model. Terminal and net indices are local to this document.
#[derive(Debug)]
pub struct Document<'a> {
    components: Vec<Component<'a>>,
    wires: Vec<Wire<'a>>,
    nets: Vec<Net<'a>>,
    pub placements: Vec<(usize, Place<'a>)>,
    sheet: Sheet,
    options: Options<'a>,
}
impl<'a> Document<'a> {
    pub fn components(&self) -> &[Component<'a>] {
        &self.components
    }
    pub fn wires(&self) -> &[Wire<'a>] {
        &self.wires
    }
    /// Wired nets in source order. Each UML relation has its own unnamed net.
    pub fn nets(&self) -> &[Net<'a>] {
        &self.nets
    }
    pub fn sheet(&self) -> Sheet {
        self.sheet
    }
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
