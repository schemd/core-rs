//! Typed Abstract Syntax Tree (AST) for schemd diagrams.
//!
//! Provides strongly typed enums for all 115 component kinds, drafting standards,
//! semantic colors, orientations, wire curves, markers, UML relations, and
//! family variants, with lossless bidirectional conversion to/from the DSL.

use super::*;
use std::fmt::Write;
use std::str::FromStr;

macro_rules! string_enum {
    ($(#[$meta:meta])* $vis:vis enum $name:ident { $($variant:ident => $str:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        $vis enum $name {
            $($variant),+
        }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $str),+
                }
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
        impl FromStr for $name {
            type Err = Error;
            fn from_str(s: &str) -> Result<Self> {
                match s {
                    $($str => Ok(Self::$variant),)+
                    _ => Err(err(
                        Code::Option,
                        0,
                        format!("unknown {} value '{s}'", stringify!($name)),
                    )
                    .with_subcode(Subcode::MalformedOption)),
                }
            }
        }
    };
}

string_enum! {
    /// All 115 canonical `@schemd/core` component kinds.
    pub enum ComponentKind {
        Resistor => "resistor",
        Capacitor => "capacitor",
        Inductor => "inductor",
        Diode => "diode",
        Transistor => "transistor",
        Port => "port",
        Ground => "ground",
        Source => "source",
        Junction => "junction",
        Testpoint => "testpoint",
        Connector => "connector",
        Power => "power",
        Switch => "switch",
        Protection => "protection",
        Amplifier => "amplifier",
        Resonator => "resonator",
        Meter => "meter",
        Load => "load",
        Nand => "nand",
        Nor => "nor",
        Xor => "xor",
        Xnor => "xnor",
        And => "and",
        Or => "or",
        Not => "not",
        Buffer => "buffer",
        Logic => "logic",
        Clock => "clock",
        Flipflop => "flipflop",
        Mux => "mux",
        Encoder => "encoder",
        Decoder => "decoder",
        Register => "register",
        Counter => "counter",
        Adder => "adder",
        Comparator => "comparator",
        Bus => "bus",
        Hadamard => "hadamard",
        Cnot => "cnot",
        Qgate => "qgate",
        Xgate => "xgate",
        Ygate => "ygate",
        Zgate => "zgate",
        Sgate => "sgate",
        Sdg => "sdg",
        Tgate => "tgate",
        Tdg => "tdg",
        Sx => "sx",
        Phase => "phase",
        Rx => "rx",
        Ry => "ry",
        Rz => "rz",
        Ugate => "ugate",
        Measure => "measure",
        Reset => "reset",
        Prepare => "prepare",
        Swap => "swap",
        Control => "control",
        Cz => "cz",
        Cphase => "cphase",
        Toffoli => "toffoli",
        Controlled => "controlled",
        Barrier => "barrier",
        Delay => "delay",
        ClassicalBit => "classical-bit",
        ClassicalRegister => "classical-register",
        Class => "class",
        Interface => "interface",
        ProvidedInterface => "provided-interface",
        RequiredInterface => "required-interface",
        Enumeration => "enumeration",
        Datatype => "datatype",
        Object => "object",
        Component => "component",
        ComponentPort => "component-port",
        Artifact => "artifact",
        Node => "node",
        Device => "device",
        Execution => "execution",
        System => "system",
        Actor => "actor",
        Usecase => "usecase",
        State => "state",
        Lifeline => "lifeline",
        Action => "action",
        Decision => "decision",
        Merge => "merge",
        Fork => "fork",
        Join => "join",
        ActivityFinal => "activity-final",
        FlowFinal => "flow-final",
        ObjectNode => "object-node",
        SendSignal => "send-signal",
        ReceiveSignal => "receive-signal",
        Partition => "partition",
        Activation => "activation",
        Destruction => "destruction",
        Fragment => "fragment",
        Interaction => "interaction",
        Gate => "gate",
        Found => "found",
        Lost => "lost",
        Choice => "choice",
        StateJunction => "state-junction",
        History => "history",
        Entry => "entry",
        Exit => "exit",
        Terminate => "terminate",
        Region => "region",
        Note => "note",
        Package => "package",
        Initial => "initial",
        Final => "final",
        Ic => "ic",
        Transformer => "transformer",
    }
}

impl ComponentKind {
    /// Return the schema metadata for this kind.
    pub fn schema(self) -> Schema {
        schema(self.as_str()).expect("every ComponentKind has a generated schema")
    }

    /// Return the domain family of this component kind.
    pub fn family(self) -> Family {
        self.schema().family
    }
}

string_enum! {
    /// Quarter-turn component orientation.
    pub enum Orientation {
        Right => "right",
        Down => "down",
        Left => "left",
        Up => "up",
    }
}

string_enum! {
    /// Label anchor placement around a component body.
    pub enum LabelPosition {
        Auto => "auto",
        Top => "top",
        Bottom => "bottom",
        Left => "left",
        Right => "right",
    }
}

string_enum! {
    /// Built-in semantic color tokens.
    pub enum SemanticColor {
        Amber => "amber",
        Blue => "blue",
        Cyan => "cyan",
        Purple => "purple",
        Slate => "slate",
        Emerald => "emerald",
        Rose => "rose",
    }
}

string_enum! {
    /// Wire stroke style.
    pub enum Stroke {
        Solid => "solid",
        Dashed => "dashed",
    }
}

string_enum! {
    /// Wire signal domain.
    pub enum SignalKind {
        Electrical => "electrical",
        Digital => "digital",
        Quantum => "quantum",
        Classical => "classical",
    }
}

string_enum! {
    /// Wire endpoint marker shape.
    pub enum Marker {
        None => "none",
        Arrow => "arrow",
        OpenArrow => "open-arrow",
        Dot => "dot",
        Triangle => "triangle",
        Diamond => "diamond",
        DiamondFilled => "diamond-filled",
    }
}

string_enum! {
    /// UML relationship kinds.
    pub enum UmlRelation {
        Association => "association",
        Dependency => "dependency",
        Generalization => "generalization",
        Realization => "realization",
        Aggregation => "aggregation",
        Composition => "composition",
        Message => "message",
        Synchronous => "synchronous",
        Asynchronous => "asynchronous",
        Return => "return",
        ControlFlow => "control-flow",
        ObjectFlow => "object-flow",
        Assembly => "assembly",
        Delegation => "delegation",
        Transition => "transition",
        Include => "include",
        Extend => "extend",
    }
}

string_enum! {
    /// Relative placement relation kind.
    pub enum PlacementKind {
        LeftOf => "left-of",
        RightOf => "right-of",
        Above => "above",
        Below => "below",
        AlignedX => "aligned-x",
        AlignedY => "aligned-y",
    }
}

string_enum! {
    /// Resistor variants (`type=...`).
    pub enum ResistorType {
        Fixed => "fixed",
        Variable => "variable",
        Rheostat => "rheostat",
        Potentiometer => "potentiometer",
        Thermistor => "thermistor",
        Ldr => "ldr",
    }
}

string_enum! {
    /// Capacitor variants (`type=...`).
    pub enum CapacitorType {
        Fixed => "fixed",
        Variable => "variable",
        Polarized => "polarized",
    }
}

string_enum! {
    /// Inductor variants (`type=...`).
    pub enum InductorType {
        Fixed => "fixed",
        Coupled => "coupled",
        Transformer => "transformer",
    }
}

string_enum! {
    /// Two-winding `transformer` core style (`core=...`).
    pub enum TransformerCore {
        Iron => "iron",
        Air => "air",
    }
}

string_enum! {
    /// Two-winding `transformer` polarity dot arrangement (`dots=...`).
    pub enum TransformerDots {
        None => "none",
        Same => "same",
        Opposite => "opposite",
    }
}

string_enum! {
    /// Diode variants (`type=...`).
    pub enum DiodeType {
        Standard => "standard",
        Schottky => "schottky",
        Zener => "zener",
        Led => "led",
        Photodiode => "photodiode",
        Varactor => "varactor",
        Scr => "scr",
        Triac => "triac",
    }
}

string_enum! {
    /// Transistor variants (`type=...`).
    pub enum TransistorType {
        Npn => "npn",
        Pnp => "pnp",
        Nmos => "nmos",
        Pmos => "pmos",
        Njfet => "njfet",
        Pjfet => "pjfet",
        Nigbt => "nigbt",
        Pigbt => "pigbt",
    }
}

string_enum! {
    /// Source variants (`type=...`).
    pub enum SourceType {
        VoltageDc => "voltage-dc",
        VoltageAc => "voltage-ac",
        VoltagePulse => "voltage-pulse",
        CurrentDc => "current-dc",
        CurrentAc => "current-ac",
        Battery => "battery",
        Vcvs => "vcvs",
        Vccs => "vccs",
        Ccvs => "ccvs",
        Cccs => "cccs",
    }
}

string_enum! {
    /// Switch variants (`type=...`).
    pub enum SwitchType {
        Spst => "spst",
        SpstClosed => "spst-closed",
        Spdt => "spdt",
        Pushbutton => "pushbutton",
        PushbuttonNc => "pushbutton-nc",
        Relay => "relay",
    }
}

string_enum! {
    /// Ground symbol styles (`style=...`).
    pub enum GroundStyle {
        Signal => "signal",
        Earth => "earth",
        Chassis => "chassis",
    }
}

string_enum! {
    /// Amplifier variants (`type=...`).
    pub enum AmplifierType {
        Opamp => "opamp",
        Comparator => "comparator",
        Instrumentation => "instrumentation",
    }
}

/// A component or wire color value.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Color {
    Semantic(SemanticColor),
    Css(String),
    Alias(String),
}

impl Default for Color {
    fn default() -> Self {
        Self::Semantic(SemanticColor::Slate)
    }
}

impl Color {
    /// Create a CSS color (e.g. `"#ff6600"`, `"rgb(10, 20, 30)"`).
    pub fn css(value: impl Into<String>) -> Self {
        Self::Css(value.into())
    }

    /// Create a custom semantic alias (e.g. `"power-rail"` -> `#power-rail`).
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

/// A `component.port` endpoint in an AST connection or `expose` declaration.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Endpoint {
    pub component: String,
    pub port: String,
}

impl Endpoint {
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

/// One relative placement constraint in a typed AST.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacementRelation {
    pub kind: PlacementKind,
    pub target: String,
    pub port: Option<String>,
    pub gap: Option<f64>,
    pub own_port: Option<String>,
}

/// Component placement specification in a typed AST.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Placement {
    At(Point),
    Relative(Vec<PlacementRelation>),
    #[default]
    Draft,
}

impl Placement {
    fn write_dsl(&self, out: &mut String) {
        match self {
            Self::At(p) => {
                let _ = write!(out, " at ({}, {})", format_number(p.x), format_number(p.y));
            }
            Self::Relative(rels) => {
                for r in rels {
                    out.push(' ');
                    out.push_str(r.kind.as_str());
                    if matches!(r.kind, PlacementKind::AlignedX | PlacementKind::AlignedY) {
                        out.push_str(" with");
                    }
                    out.push(' ');
                    out.push_str(&r.target);
                    if let Some(port) = &r.port {
                        out.push('.');
                        out.push_str(port);
                    }
                    if let Some(gap) = r.gap {
                        let _ = write!(out, " by {}", format_number(gap));
                    }
                    if let Some(own) = &r.own_port {
                        out.push_str(" at ");
                        out.push_str(own);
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
    pub kind: ComponentKind,
    pub id: String,
    pub label: Option<String>,
    pub placement: Placement,
    pub color: Color,
    pub options: Vec<(String, String)>,
}

impl ComponentDecl {
    fn write_dsl(&self, out: &mut String) {
        let _ = write!(out, "{}:{}", self.kind.as_str(), self.id);
        if let Some(label) = &self.label {
            if !label.is_empty() {
                let _ = write!(out, " \"{label}\"");
            }
        }
        self.placement.write_dsl(out);
        let _ = write!(out, " {}", self.color);
        if !self.options.is_empty() {
            out.push_str(" [");
            for (i, (k, v)) in self.options.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                let _ = write!(out, "{k}={}", format::value(v));
            }
            out.push(']');
        }
    }
}

/// Typed wire / UML relation declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectionDecl {
    pub from: Endpoint,
    pub to: Endpoint,
    pub color: Color,
    pub curve: Curve,
    pub stroke: Option<Stroke>,
    pub signal: Option<SignalKind>,
    pub relation: Option<UmlRelation>,
    pub marker_start: Option<Marker>,
    pub marker_end: Option<Marker>,
    pub net: Option<String>,
    pub width: Option<u16>,
    pub trunk: bool,
    pub label: Option<String>,
}

impl ConnectionDecl {
    fn write_dsl(&self, out: &mut String) {
        let _ = write!(out, "{} -> {} {}", self.from, self.to, self.color);
        let mut tokens: Vec<String> = Vec::new();
        if self.curve != Curve::Line {
            tokens.push(
                match self.curve {
                    Curve::Line => "line",
                    Curve::Ortho => "ortho",
                    Curve::Bezier => "bezier",
                }
                .to_owned(),
            );
        }
        if let Some(sig) = self.signal {
            tokens.push(sig.as_str().to_owned());
        }
        if let Some(rel) = self.relation {
            tokens.push(rel.as_str().to_owned());
        }
        if let Some(stroke) = self.stroke {
            tokens.push(stroke.as_str().to_owned());
        }
        if let Some(m) = self.marker_start {
            if m != Marker::None {
                tokens.push(format!("marker-start={}", m.as_str()));
            }
        }
        if let Some(m) = self.marker_end {
            if m != Marker::None {
                tokens.push(format!("marker-end={}", m.as_str()));
            }
        }
        if let Some(net) = &self.net {
            tokens.push(format!("net={net}"));
        }
        if let Some(width) = self.width {
            tokens.push(format!("width={width}"));
        }
        if self.trunk {
            tokens.push("trunk".to_owned());
        }
        if let Some(label) = &self.label {
            tokens.push(format!("label={}", format::value(label)));
        }
        if !tokens.is_empty() {
            out.push_str(" [");
            out.push_str(&tokens.join(" "));
            out.push(']');
        }
    }
}

/// Typed subcircuit instantiation.
#[derive(Debug, Clone, PartialEq)]
pub struct SubcircuitInstance {
    pub subcircuit: String,
    pub id: String,
    pub placement: Placement,
    pub params: Vec<(String, String)>,
}

impl SubcircuitInstance {
    fn write_dsl(&self, out: &mut String) {
        let _ = write!(out, "{}:{}", self.subcircuit, self.id);
        self.placement.write_dsl(out);
        if !self.params.is_empty() {
            out.push_str(" [");
            for (i, (k, v)) in self.params.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                let _ = write!(out, "{k}={}", format::value(v));
            }
            out.push(']');
        }
    }
}

/// Typed reusable `subcircuit` block declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct SubcircuitDecl {
    pub name: String,
    pub params: Vec<(String, Option<String>)>,
    pub components: Vec<ComponentDecl>,
    pub instances: Vec<SubcircuitInstance>,
    pub connections: Vec<ConnectionDecl>,
    pub exposes: Vec<(String, Endpoint)>,
}

impl SubcircuitDecl {
    fn write_dsl(&self, out: &mut String) {
        let _ = write!(out, "subcircuit {}", self.name);
        if !self.params.is_empty() {
            out.push_str(" [");
            for (i, (k, default)) in self.params.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push_str(k);
                if let Some(val) = default {
                    let _ = write!(out, "={}", format::value(val));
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
        for (name, target) in &self.exposes {
            let _ = writeln!(out, "  expose {name} = {target}");
        }
        out.push_str("}\n");
    }
}

/// Complete typed AST for a schemd schematic document.
#[derive(Debug, Clone, PartialEq)]
pub struct SchematicAst {
    pub title: String,
    pub bounds: Option<(u32, u32)>,
    pub standard: Standard,
    pub labels: Labels,
    pub subcircuits: Vec<SubcircuitDecl>,
    pub components: Vec<ComponentDecl>,
    pub instances: Vec<SubcircuitInstance>,
    pub connections: Vec<ConnectionDecl>,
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
        }
    }
}

impl SchematicAst {
    /// Serialize this typed AST to canonical schemd DSL source text.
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
        out
    }

    /// Format the matching Markdown fence info string (without backticks).
    pub fn fence(&self) -> String {
        let mut out = String::from("schemd");
        match self.bounds {
            Some((w, h)) => {
                let _ = write!(out, " bounds=\"{w}x{h}\"");
            }
            None => out.push_str(" bounds=\"auto\""),
        }
        let _ = write!(out, " title=\"{}\"", self.title);
        if self.standard == Standard::Iec {
            out.push_str(" standard=\"iec\"");
        }
        match self.labels {
            Labels::Both => {}
            Labels::Id => out.push_str(" labels=\"id\""),
            Labels::Value => out.push_str(" labels=\"value\""),
            Labels::None => out.push_str(" labels=\"none\""),
        }
        out
    }

    /// Build `Options` referencing this AST's header fields.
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
    pub fn typed_kind(&self) -> ComponentKind {
        ComponentKind::from_str(self.kind).expect("compiled component kind is always valid")
    }
}

impl Document<'_> {
    /// Convert this validated, compiled document into a strongly typed [`SchematicAst`].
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
        SchematicAst {
            title: self.options.title.to_owned(),
            bounds: self.options.bounds,
            standard: self.options.standard,
            labels: self.options.labels,
            subcircuits: Vec::new(),
            components,
            instances: Vec::new(),
            connections,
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
