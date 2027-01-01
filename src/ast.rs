//! Typed Abstract Syntax Tree (AST) for schemd diagrams.
//!
//! Provides strongly typed enums for all 115 component kinds, drafting standards,
//! semantic colors, orientations, wire curves, markers, UML relations, and
//! family variants, with lossless bidirectional conversion to/from the DSL.

use super::*;
use std::str::FromStr;

macro_rules! enum_traits {
    ($name:ident) => {
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
        impl TryFrom<&str> for $name {
            type Error = Error;
            fn try_from(s: &str) -> Result<Self> {
                Self::from_str(s)
            }
        }
    };
}

macro_rules! string_enum {
    ($(#[$meta:meta])* $vis:vis enum $name:ident { $($variant:ident => $str:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        $vis enum $name { $(#[doc = concat!("The `", $str, "` variant.")] $variant),+ }
        impl $name {
            /// All defined variants in canonical order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            /// Canonical schemd DSL string spelling.
            #[must_use]
            pub const fn as_str(self) -> &'static str { match self { $(Self::$variant => $str),+ } }
        }
        enum_traits!($name);
        impl FromStr for $name {
            type Err = Error;
            fn from_str(s: &str) -> Result<Self> {
                match s {
                    $($str => Ok(Self::$variant),)+
                    _ => Err(err(Code::Option, 0, format!("unknown {} value '{s}'", stringify!($name)))
                        .with_subcode(Subcode::MalformedOption)),
                }
            }
        }
    };
}

macro_rules! table_enum {
    ($(#[$meta:meta])* $vis:vis enum $name:ident ($table:path) { $($variant:ident),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        $vis enum $name { $(#[doc = concat!("The `", stringify!($variant), "` variant.")] $variant),+ }
        impl $name {
            /// All defined variants in canonical order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            /// Canonical schemd DSL string spelling.
            #[must_use]
            pub const fn as_str(self) -> &'static str { $table[self as usize] }
        }
        enum_traits!($name);
        impl FromStr for $name {
            type Err = Error;
            fn from_str(s: &str) -> Result<Self> {
                $table.iter().position(|&v| v == s).map(|i| Self::ALL[i]).ok_or_else(|| {
                    err(Code::Option, 0, format!("unknown {} value '{s}'", stringify!($name)))
                        .with_subcode(Subcode::MalformedOption)
                })
            }
        }
    };
}

table_enum! {
    /// All 115 canonical `@schemd/core` component kinds.
    #[non_exhaustive]
    pub enum ComponentKind (generated::KINDS) {
        Resistor, Capacitor, Inductor, Diode, Transistor, Port, Ground, Source, Junction,
        Testpoint, Connector, Power, Switch, Protection, Amplifier, Resonator, Meter, Load,
        Nand, Nor, Xor, Xnor, And, Or, Not, Buffer, Logic, Clock, Flipflop, Mux, Encoder,
        Decoder, Register, Counter, Adder, Comparator, Bus, Hadamard, Cnot, Qgate, Xgate,
        Ygate, Zgate, Sgate, Sdg, Tgate, Tdg, Sx, Phase, Rx, Ry, Rz, Ugate, Measure, Reset,
        Prepare, Swap, Control, Cz, Cphase, Toffoli, Controlled, Barrier, Delay, ClassicalBit,
        ClassicalRegister, Class, Interface, ProvidedInterface, RequiredInterface, Enumeration,
        Datatype, Object, Component, ComponentPort, Artifact, Node, Device, Execution, System,
        Actor, Usecase, State, Lifeline, Action, Decision, Merge, Fork, Join, ActivityFinal,
        FlowFinal, ObjectNode, SendSignal, ReceiveSignal, Partition, Activation, Destruction,
        Fragment, Interaction, Gate, Found, Lost, Choice, StateJunction, History, Entry, Exit,
        Terminate, Region, Note, Package, Initial, Final, Ic, Transformer,
    }
}

impl ComponentKind {
    /// Return the schema metadata for this kind.
    #[must_use]
    pub fn schema(self) -> Schema {
        schema(self.as_str()).expect("every ComponentKind has a generated schema")
    }

    /// Return the domain family of this component kind.
    #[must_use]
    pub fn family(self) -> Family {
        self.schema().family
    }
}

table_enum! {
    /// Quarter-turn component orientation.
    pub enum Orientation (generated::ORIENTATIONS) { Right, Down, Left, Up }
}

table_enum! {
    /// Label anchor placement around a component body.
    pub enum LabelPosition (generated::LABEL_POS) { Auto, Top, Bottom, Left, Right }
}

table_enum! {
    /// Side of a directed reference that carries its arrow, signs and label.
    pub enum AnnotationSide (generated::LABEL_POS) { Auto, Top, Bottom, Left, Right }
}

string_enum! {
    /// Drawing style of a voltage reference.
    #[non_exhaustive]
    pub enum AnnotationStyle { Arrow => "arrow", Signs => "signs" }
}

string_enum! {
    /// Position of a current arrow along its path.
    pub enum AnnotationPosition { Before => "before", Mid => "mid", After => "after" }
}

string_enum! {
    /// Built-in semantic color tokens.
    #[non_exhaustive]
    pub enum SemanticColor {
        Amber => "amber", Blue => "blue", Cyan => "cyan", Purple => "purple",
        Slate => "slate", Emerald => "emerald", Rose => "rose",
    }
}

string_enum! {
    /// Wire stroke style.
    #[non_exhaustive]
    pub enum Stroke { Solid => "solid", Dashed => "dashed" }
}

table_enum! {
    /// Wire signal domain.
    #[non_exhaustive]
    pub enum SignalKind (generated::SIGNALS) { Electrical, Digital, Quantum, Classical }
}

table_enum! {
    /// Wire endpoint marker shape.
    #[non_exhaustive]
    pub enum Marker (generated::MARKERS) { None, Arrow, OpenArrow, Dot, Triangle, Diamond, DiamondFilled }
}

table_enum! {
    /// UML relationship kinds.
    #[non_exhaustive]
    pub enum UmlRelation (generated::RELATIONS) {
        Association, Dependency, Generalization, Realization, Aggregation, Composition,
        Message, Synchronous, Asynchronous, Return, ControlFlow, ObjectFlow, Assembly,
        Delegation, Transition, Include, Extend,
    }
}

string_enum! {
    /// Relative placement relation kind.
    pub enum PlacementKind {
        LeftOf => "left-of", RightOf => "right-of", Above => "above",
        Below => "below", AlignedX => "aligned-x", AlignedY => "aligned-y",
    }
}

table_enum! {
    /// Resistor variants (`type=...`).
    #[non_exhaustive]
    pub enum ResistorType (generated::RESISTOR_TYPES) { Fixed, Variable, Rheostat, Potentiometer, Thermistor, Ldr }
}

table_enum! {
    /// Capacitor variants (`type=...`).
    #[non_exhaustive]
    pub enum CapacitorType (generated::CAPACITOR_TYPES) { Fixed, Variable, Polarized }
}

table_enum! {
    /// Inductor variants (`type=...`).
    #[non_exhaustive]
    pub enum InductorType (generated::INDUCTOR_TYPES) { Fixed, Coupled, Transformer }
}

table_enum! {
    /// Two-winding `transformer` core style (`core=...`).
    #[non_exhaustive]
    pub enum TransformerCore (generated::TRANSFORMER_CORES) { Iron, Air }
}

table_enum! {
    /// Two-winding `transformer` polarity dot arrangement (`dots=...`).
    #[non_exhaustive]
    pub enum TransformerDots (generated::TRANSFORMER_DOTS) { None, Same, Opposite }
}

table_enum! {
    /// Diode variants (`type=...`).
    #[non_exhaustive]
    pub enum DiodeType (generated::DIODE_TYPES) { Standard, Schottky, Zener, Led, Photodiode, Varactor, Scr, Triac }
}

table_enum! {
    /// Transistor variants (`type=...`).
    #[non_exhaustive]
    pub enum TransistorType (generated::TRANSISTOR_TYPES) { Npn, Pnp, Nmos, Pmos, Njfet, Pjfet, Nigbt, Pigbt }
}

table_enum! {
    /// Transistor outline (`enclosure=...`).
    #[non_exhaustive]
    pub enum TransistorEnclosure (generated::TRANSISTOR_ENCLOSURES) { Circle, None }
}

table_enum! {
    /// Source variants (`type=...`).
    #[non_exhaustive]
    pub enum SourceType (generated::SOURCE_TYPES) {
        VoltageDc, VoltageAc, VoltagePulse, CurrentDc, CurrentAc, Battery, Vcvs, Vccs, Ccvs, Cccs,
    }
}

table_enum! {
    /// Switch variants (`type=...`).
    #[non_exhaustive]
    pub enum SwitchType (generated::SWITCH_TYPES) { Spst, SpstClosed, Spdt, Pushbutton, PushbuttonNc, Relay }
}

string_enum! {
    /// Ground symbol styles (`style=...`).
    #[non_exhaustive]
    pub enum GroundStyle { Signal => "signal", Earth => "earth", Chassis => "chassis" }
}

table_enum! {
    /// Amplifier variants (`type=...`).
    #[non_exhaustive]
    pub enum AmplifierType (generated::AMPLIFIER_TYPES) { Opamp, Comparator, Instrumentation }
}

/// A component or wire color value.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Color {
    /// A built-in semantic color token (`#amber`, `#blue`, etc.).
    Semantic(SemanticColor),
    /// A literal CSS color value (`#1d4ed8`, `rgb(...)`, etc.).
    Css(String),
    /// A custom theme color alias (`#power-rail`).
    Alias(String),
}

impl Default for Color {
    fn default() -> Self {
        Self::Semantic(SemanticColor::Slate)
    }
}

impl Color {
    /// Create a CSS color (e.g. `"#ff6600"`, `"rgb(10, 20, 30)"`).
    #[must_use]
    pub fn css(value: impl Into<String>) -> Self {
        Self::Css(value.into())
    }

    /// Create a custom semantic alias (e.g. `"power-rail"` -> `#power-rail`).
    #[must_use]
    pub fn alias(name: impl Into<String>) -> Self {
        let s = name.into();
        Self::Alias(s.trim_start_matches('#').to_owned())
    }

    /// Parse a color token from DSL syntax (e.g. `"#amber"`, `"#1d4ed8"`, `"rgb(1,2,3)"`).
    pub fn parse_dsl(raw: &str) -> Result<Self> {
        let (kind, val) = parse_color(raw)?;
        match kind {
            "css" => Ok(Self::Css(val)),
            "token" => Ok(Self::Semantic(
                SemanticColor::from_str(&val).unwrap_or(SemanticColor::Slate),
            )),
            _ => {
                if val == "rose" {
                    Ok(Self::Semantic(SemanticColor::Rose))
                } else {
                    Ok(Self::Alias(val))
                }
            }
        }
    }
}

impl FromStr for Color {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        Self::parse_dsl(s)
    }
}

impl TryFrom<&str> for Color {
    type Error = Error;
    fn try_from(s: &str) -> Result<Self> {
        Self::parse_dsl(s)
    }
}

impl From<SemanticColor> for Color {
    fn from(c: SemanticColor) -> Self {
        Self::Semantic(c)
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Semantic(c) => write!(f, "#{}", c.as_str()),
            Self::Css(s) => f.write_str(s),
            Self::Alias(s) => write!(f, "#{s}"),
        }
    }
}

/// `component.port` endpoint in an AST connection or `expose`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Endpoint {
    /// Component ID.
    pub component: String,
    /// Port name or alias.
    pub port: String,
}

impl Endpoint {
    /// Create a `component.port` endpoint.
    #[must_use]
    pub fn new(component: impl Into<String>, port: impl Into<String>) -> Self {
        Self {
            component: component.into(),
            port: port.into(),
        }
    }
}

impl<C: Into<String>, P: Into<String>> From<(C, P)> for Endpoint {
    fn from((component, port): (C, P)) -> Self {
        Self::new(component, port)
    }
}

impl fmt::Display for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.component, self.port)
    }
}

/// Relative placement constraint.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacementRelation {
    /// Relation kind.
    pub kind: PlacementKind,
    /// Target component ID.
    pub target: String,
    /// Target port name.
    pub port: Option<String>,
    /// Explicit spacing (`by <gap>`).
    pub gap: Option<f64>,
    /// Local port (`at <own_port>`).
    pub own_port: Option<String>,
}

/// Component placement specification.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Placement {
    /// Explicit `at (x, y)` coordinates.
    At(Point),
    /// Relative placement constraints.
    Relative(Vec<PlacementRelation>),
    /// Automatic draft placement.
    #[default]
    Draft,
}

impl Placement {
    fn write_dsl(&self, out: &mut String) {
        match self {
            Self::At(p) => w!(out, " at ({}, {})", format_number(p.x), format_number(p.y)),
            Self::Relative(rels) => {
                for r in rels {
                    w!(
                        out,
                        " {}{} {}",
                        r.kind,
                        if matches!(r.kind, PlacementKind::AlignedX | PlacementKind::AlignedY) {
                            " with"
                        } else {
                            ""
                        },
                        r.target
                    );
                    if let Some(port) = &r.port {
                        w!(out, ".{port}");
                    }
                    if let Some(gap) = r.gap {
                        w!(out, " by {}", format_number(gap));
                    }
                    if let Some(own) = &r.own_port {
                        w!(out, " at {own}");
                    }
                }
            }
            Self::Draft => {}
        }
    }
}

/// Typed component declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct ComponentDecl {
    /// Component symbol kind.
    pub kind: ComponentKind,
    /// Unique identifier within the schematic or subcircuit.
    pub id: String,
    /// Optional display value/label (supports schemd micro-math syntax).
    pub label: Option<String>,
    /// Placement strategy (`at`, relative, or draft).
    pub placement: Placement,
    /// Semantic token, alias, or CSS color.
    pub color: Color,
    /// Bracketed `key=value` options.
    pub options: Vec<(String, String)>,
}

fn write_kv(out: &mut String, opts: &[(String, String)]) {
    if !opts.is_empty() {
        out.push_str(" [");
        for (i, (k, v)) in opts.iter().enumerate() {
            w!(
                out,
                "{}{k}={}",
                if i > 0 { " " } else { "" },
                format::value(v)
            );
        }
        out.push(']');
    }
}

impl ComponentDecl {
    fn write_dsl(&self, out: &mut String) {
        w!(out, "{}:{}", self.kind, self.id);
        if let Some(label) = self.label.as_deref().filter(|s| !s.is_empty()) {
            w!(out, " \"{label}\"");
        }
        self.placement.write_dsl(out);
        w!(out, " {}", self.color);
        write_kv(out, &self.options);
    }
}

/// Typed wire / UML relation declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectionDecl {
    /// Source endpoint.
    pub from: Endpoint,
    /// Target endpoint.
    pub to: Endpoint,
    /// Stroke color.
    pub color: Color,
    /// Routing curve.
    pub curve: Curve,
    /// Stroke style.
    pub stroke: Option<Stroke>,
    /// Signal domain.
    pub signal: Option<SignalKind>,
    /// UML relation kind.
    pub relation: Option<UmlRelation>,
    /// Start marker.
    pub marker_start: Option<Marker>,
    /// End marker.
    pub marker_end: Option<Marker>,
    /// Explicit net name.
    pub net: Option<String>,
    /// Bus width.
    pub width: Option<u16>,
    /// Branch from/into a trunk.
    pub trunk: bool,
    /// Callout label.
    pub label: Option<String>,
}

impl ConnectionDecl {
    fn write_dsl(&self, out: &mut String) {
        w!(out, "{} -> {} {}", self.from, self.to, self.color);
        let mut any = false;
        let mut sep = |out: &mut String| {
            out.push_str(if any { " " } else { " [" });
            any = true;
        };
        if self.curve != Curve::Line {
            sep(out);
            out.push_str(self.curve.as_str());
        }
        for s in [
            self.signal.map(SignalKind::as_str),
            self.relation.map(UmlRelation::as_str),
            self.stroke.map(Stroke::as_str),
        ]
        .into_iter()
        .flatten()
        {
            sep(out);
            out.push_str(s);
        }
        for (k, m) in [
            ("marker-start", self.marker_start),
            ("marker-end", self.marker_end),
        ] {
            if let Some(m) = m.filter(|&m| m != Marker::None) {
                sep(out);
                w!(out, "{k}={m}");
            }
        }
        if let Some(net) = &self.net {
            sep(out);
            w!(out, "net={net}");
        }
        if let Some(w) = self.width {
            sep(out);
            w!(out, "width={w}");
        }
        if self.trunk {
            sep(out);
            out.push_str("trunk");
        }
        if let Some(label) = &self.label {
            sep(out);
            w!(out, "label={}", format::value(label));
        }
        if any {
            out.push(']');
        }
    }
}

/// Typed voltage or current reference declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct AnnotationDecl {
    /// Quantity with its style or position.
    pub quantity: Quantity,
    /// Optional display label (supports schemd micro-math syntax).
    pub label: Option<String>,
    /// Positive terminal of a voltage, or the start of a current.
    pub from: Endpoint,
    /// Negative terminal of a voltage, or the end of a current.
    pub to: Endpoint,
    /// Reference color.
    pub color: Color,
    /// Side of the measured path.
    pub side: AnnotationSide,
}

impl AnnotationDecl {
    fn write_dsl(&self, out: &mut String) {
        out.push_str(&annotations::declaration(
            self.quantity,
            self.label.as_deref().unwrap_or(""),
            self.side,
            [&self.from, &self.to],
            &self.color.to_string(),
        ));
    }
}

/// Typed subcircuit instantiation.
#[derive(Debug, Clone, PartialEq)]
pub struct SubcircuitInstance {
    /// Referenced `subcircuit` name.
    pub subcircuit: String,
    /// Instance ID prefix.
    pub id: String,
    /// Placement specification.
    pub placement: Placement,
    /// Parameter overrides.
    pub params: Vec<(String, String)>,
}

impl SubcircuitInstance {
    fn write_dsl(&self, out: &mut String) {
        w!(out, "{}:{}", self.subcircuit, self.id);
        self.placement.write_dsl(out);
        write_kv(out, &self.params);
    }
}

/// Reusable `subcircuit` block declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct SubcircuitDecl {
    /// Block name.
    pub name: String,
    /// Parameters `(name, default)`.
    pub params: Vec<(String, Option<String>)>,
    /// Internal components.
    pub components: Vec<ComponentDecl>,
    /// Nested instances.
    pub instances: Vec<SubcircuitInstance>,
    /// Internal connections.
    pub connections: Vec<ConnectionDecl>,
    /// Internal references.
    pub annotations: Vec<AnnotationDecl>,
    /// Exposed `(public_port, internal_endpoint)` pairs.
    pub exposes: Vec<(String, Endpoint)>,
}

impl SubcircuitDecl {
    fn write_dsl(&self, out: &mut String) {
        w!(out, "subcircuit {}", self.name);
        if !self.params.is_empty() {
            out.push_str(" [");
            for (i, (k, default)) in self.params.iter().enumerate() {
                w!(out, "{}{k}", if i > 0 { " " } else { "" });
                if let Some(val) = default {
                    w!(out, "={}", format::value(val));
                }
            }
            out.push(']');
        }
        out.push_str(" {\n");
        for c in &self.components {
            out.push_str("  ");
            c.write_dsl(out);
            out.push('\n');
        }
        for inst in &self.instances {
            out.push_str("  ");
            inst.write_dsl(out);
            out.push('\n');
        }
        for w in &self.connections {
            out.push_str("  ");
            w.write_dsl(out);
            out.push('\n');
        }
        for a in &self.annotations {
            out.push_str("  ");
            a.write_dsl(out);
            out.push('\n');
        }
        for (name, target) in &self.exposes {
            w!(out, "  expose {name} = {target}\n");
        }
        out.push_str("}\n");
    }
}

/// Complete typed AST for a schemd schematic.
#[derive(Debug, Clone, PartialEq)]
pub struct SchematicAst {
    /// Schematic `<title>`.
    pub title: String,
    /// Fixed sheet `(width, height)`.
    pub bounds: Option<(u32, u32)>,
    /// Drafting standard.
    pub standard: Standard,
    /// Label visibility.
    pub labels: Labels,
    /// `subcircuit` definitions.
    pub subcircuits: Vec<SubcircuitDecl>,
    /// Top-level components.
    pub components: Vec<ComponentDecl>,
    /// Top-level instances.
    pub instances: Vec<SubcircuitInstance>,
    /// Top-level connections.
    pub connections: Vec<ConnectionDecl>,
    /// Top-level references.
    pub annotations: Vec<AnnotationDecl>,
}

impl Default for SchematicAst {
    fn default() -> Self {
        Self {
            title: "Engineering schematic".to_owned(),
            bounds: None,
            standard: Standard::Ieee,
            labels: Labels::Both,
            subcircuits: Vec::new(),
            components: Vec::new(),
            instances: Vec::new(),
            connections: Vec::new(),
            annotations: Vec::new(),
        }
    }
}

impl SchematicAst {
    /// Serialize this typed AST to canonical schemd DSL source text.
    #[must_use]
    pub fn to_dsl(&self) -> String {
        let mut out = String::new();
        for sc in &self.subcircuits {
            sc.write_dsl(&mut out);
            out.push('\n');
        }
        for c in &self.components {
            c.write_dsl(&mut out);
            out.push('\n');
        }
        for inst in &self.instances {
            inst.write_dsl(&mut out);
            out.push('\n');
        }
        if !self.connections.is_empty()
            && (!self.components.is_empty() || !self.instances.is_empty())
        {
            out.push('\n');
        }
        for w in &self.connections {
            w.write_dsl(&mut out);
            out.push('\n');
        }
        if !self.annotations.is_empty() {
            out.push('\n');
        }
        for a in &self.annotations {
            a.write_dsl(&mut out);
            out.push('\n');
        }
        out
    }

    /// Format the matching Markdown fence info string (without backticks).
    #[must_use]
    pub fn fence(&self) -> String {
        let mut out = String::from("schemd");
        match self.bounds {
            Some((w, h)) => w!(&mut out, " bounds=\"{w}x{h}\""),
            None => out.push_str(" bounds=\"auto\""),
        }
        w!(&mut out, " title=\"{}\"", self.title);
        if self.standard == Standard::Iec {
            out.push_str(" standard=\"iec\"");
        }
        if self.labels != Labels::Both {
            w!(&mut out, " labels=\"{}\"", self.labels);
        }
        out
    }

    /// Build `Options` referencing this AST's header fields.
    #[must_use]
    pub fn options(&self, limits: Limits) -> Options<'_> {
        Options {
            title: &self.title,
            bounds: self.bounds,
            standard: self.standard,
            labels: self.labels,
            limits,
        }
    }
}

impl Component<'_> {
    /// Return the strongly typed [`ComponentKind`] for this component.
    #[must_use]
    pub fn typed_kind(&self) -> ComponentKind {
        ComponentKind::from_str(self.kind).expect("compiled component kind is always valid")
    }
}

impl Document<'_> {
    /// Convert this validated, compiled document into a strongly typed [`SchematicAst`].
    #[must_use]
    pub fn to_ast(&self) -> SchematicAst {
        let components = self
            .components
            .iter()
            .map(|c| {
                let color = Color::parse_dsl(c.color).unwrap_or_default();
                let options = c
                    .attrs
                    .iter()
                    .map(|&(k, v)| (k.to_owned(), v.to_owned()))
                    .collect();
                ComponentDecl {
                    kind: c.typed_kind(),
                    id: c.id.to_owned(),
                    label: (!c.label.is_empty()).then(|| c.label.to_owned()),
                    placement: Placement::At(c.center),
                    color,
                    options,
                }
            })
            .collect();
        let connections = self
            .wires
            .iter()
            .map(|w| {
                let from = Endpoint::new(self.components[w.from.component].id, w.from.port);
                let to = Endpoint::new(self.components[w.to.component].id, w.to.port);
                let color = Color::parse_dsl(w.color).unwrap_or_default();
                ConnectionDecl {
                    from,
                    to,
                    color,
                    curve: w.curve,
                    stroke: w.option("stroke").and_then(|s| Stroke::from_str(s).ok()),
                    signal: w
                        .option("signal")
                        .and_then(|s| SignalKind::from_str(s).ok()),
                    relation: w
                        .option("relation")
                        .and_then(|s| UmlRelation::from_str(s).ok()),
                    marker_start: w
                        .option("marker-start")
                        .and_then(|s| Marker::from_str(s).ok()),
                    marker_end: w
                        .option("marker-end")
                        .and_then(|s| Marker::from_str(s).ok()),
                    net: w.option("net").map(str::to_owned),
                    width: w.option("width").and_then(|s| s.parse().ok()),
                    trunk: w.trunk.is_some(),
                    label: w.option("label").map(str::to_owned),
                }
            })
            .collect();
        let end = |t: Terminal<'_>| Endpoint::new(self.components[t.component].id, t.port);
        let annotations = self
            .annotations
            .iter()
            .map(|a| AnnotationDecl {
                quantity: a.quantity,
                label: (!a.label.is_empty()).then(|| a.label.to_owned()),
                from: end(a.from),
                to: end(a.to),
                color: Color::parse_dsl(a.color).unwrap_or_default(),
                side: a.side,
            })
            .collect();
        SchematicAst {
            title: self.options.title.to_owned(),
            bounds: self.options.bounds,
            standard: self.options.standard,
            labels: self.options.labels,
            subcircuits: Vec::new(),
            components,
            instances: Vec::new(),
            connections,
            annotations,
        }
    }
}

impl Compiler {
    /// Compile a typed [`SchematicAst`] using this compiler's scratch buffer.
    pub fn compile_ast<'a>(
        &'a mut self,
        ast: &'a SchematicAst,
        limits: Limits,
    ) -> Result<Document<'a>> {
        let dsl = ast.to_dsl();
        self.compile_owned_dsl(dsl, ast.options(limits))
    }
}
