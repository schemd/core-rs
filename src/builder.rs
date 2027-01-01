//! Ergonomic fluent Builder API for constructing typed schemd diagrams in Rust.

use super::ast::*;
use super::*;

macro_rules! add_parts {
    ($($name:ident => $kind:ident),+ $(,)?) => {$(
        #[doc = concat!("Add a `", stringify!($name), "` component.")]
        #[must_use]
        pub fn $name(self, id: impl Into<String>, build: impl FnOnce(ComponentBuilder) -> ComponentBuilder) -> Self {
            self.component(ComponentKind::$kind, id, build)
        }
    )+};
}

macro_rules! relatives {
    ($($name:ident => $kind:ident : $dsl:literal),+ $(,)?) => {$(
        #[doc = concat!("Place this component `", $dsl, "` `target` with an optional `gap`.")]
        #[must_use]
        pub fn $name(self, target: impl Into<String>, gap: Option<f64>) -> Self {
            self.push_rel(PlacementRelation {
                kind: PlacementKind::$kind,
                target: target.into(),
                port: None,
                gap,
                own_port: None,
            })
        }
    )+};
}

macro_rules! aligned_setters {
    ($($name:ident => $kind:ident : $axis:literal),+ $(,)?) => {$(
        #[doc = concat!($axis, " align this component (or `own_port`) with `target` (or `port`).")]
        #[must_use]
        pub fn $name(self, target: impl Into<String>, port: Option<&str>, own_port: Option<&str>) -> Self {
            self.push_rel(PlacementRelation {
                kind: PlacementKind::$kind,
                target: target.into(),
                port: port.map(str::to_owned),
                gap: None,
                own_port: own_port.map(str::to_owned),
            })
        }
    )+};
}

macro_rules! option_setters {
    ($($name:ident : $ty:ty => $opt:literal);+ $(;)?) => {$(
        #[doc = concat!("Set the `", $opt, "` option.")]
        #[must_use]
        pub fn $name(self, value: $ty) -> Self {
            self.option($opt, value.as_str())
        }
    )+};
}

macro_rules! u16_options {
    ($($name:ident => $opt:literal);+ $(;)?) => {$(
        #[doc = concat!("Set `", $opt, "=...`.")]
        #[must_use]
        pub fn $name(self, value: u16) -> Self {
            self.option($opt, value.to_string())
        }
    )+};
}

macro_rules! references {
    ($($owner:ident . $field:ident),+) => {$(
        impl $owner {
            /// Add a voltage reference that is positive at `from` and negative at `to`.
            #[must_use]
            pub fn voltage(mut self, from: impl Into<Endpoint>, to: impl Into<Endpoint>, build: impl FnOnce(VoltageBuilder) -> VoltageBuilder) -> Self {
                self.$field.annotations.push(build(VoltageBuilder::new(from.into(), to.into())).decl);
                self
            }
            /// Add a current reference that points from `from` to `to`.
            #[must_use]
            pub fn current(mut self, from: impl Into<Endpoint>, to: impl Into<Endpoint>, build: impl FnOnce(CurrentBuilder) -> CurrentBuilder) -> Self {
                self.$field.annotations.push(build(CurrentBuilder::new(from.into(), to.into())).decl);
                self
            }
        }
    )+};
}

macro_rules! reference_builder {
    ($name:ident, $quantity:ident, $setter:ident, $ty:ident, $default:ident, $doc:literal) => {
        #[doc = concat!("Fluent builder for a ", $doc, " [`AnnotationDecl`].")]
        #[derive(Debug, Clone)]
        pub struct $name {
            decl: AnnotationDecl,
        }
        impl $name {
            /// Create a reference between two terminals.
            #[must_use]
            pub fn new(from: Endpoint, to: Endpoint) -> Self {
                Self {
                    decl: AnnotationDecl {
                        quantity: Quantity::$quantity($ty::$default),
                        label: None,
                        from,
                        to,
                        color: Color::Semantic(SemanticColor::Slate),
                        side: AnnotationSide::Auto,
                    },
                }
            }
            /// Set the display label.
            #[must_use]
            pub fn label(mut self, label: impl Into<String>) -> Self {
                self.decl.label = Some(label.into());
                self
            }
            /// Set the reference color.
            #[must_use]
            pub fn color(mut self, color: impl Into<Color>) -> Self {
                self.decl.color = color.into();
                self
            }
            /// Choose the side of the measured path.
            #[must_use]
            pub fn side(mut self, side: AnnotationSide) -> Self {
                self.decl.side = side;
                self
            }
            #[doc = concat!("Set the ", stringify!($setter), " of the ", $doc, " reference.")]
            #[must_use]
            pub fn $setter(mut self, value: $ty) -> Self {
                self.decl.quantity = Quantity::$quantity(value);
                self
            }
        }
    };
}

/// Fluent builder for constructing a typed [`SchematicAst`], DSL source,
/// compiled [`Document`], or rendered SVG.
#[derive(Debug, Clone, Default)]
pub struct SchematicBuilder {
    ast: SchematicAst,
    limits: Limits,
}

impl SchematicBuilder {
    /// Create a new builder with default options.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Set the schematic `<title>`.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.ast.title = title.into();
        self
    }
    /// Set fixed sheet dimensions `(width, height)`.
    #[must_use]
    pub fn bounds(mut self, width: u32, height: u32) -> Self {
        self.ast.bounds = Some((width, height));
        self
    }
    /// Compute sheet bounds automatically.
    #[must_use]
    pub fn auto_bounds(mut self) -> Self {
        self.ast.bounds = None;
        self
    }
    /// Set drafting standard (`ieee` or `iec`).
    #[must_use]
    pub fn standard(mut self, standard: Standard) -> Self {
        self.ast.standard = standard;
        self
    }
    /// Set global label visibility mode.
    #[must_use]
    pub fn labels(mut self, labels: Labels) -> Self {
        self.ast.labels = labels;
        self
    }
    /// Set resource [`Limits`].
    #[must_use]
    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }
    /// Add a component using [`ComponentBuilder`].
    #[must_use]
    pub fn component(
        mut self,
        kind: ComponentKind,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.ast
            .components
            .push(build(ComponentBuilder::new(kind, id)).decl);
        self
    }
    add_parts!(
        resistor => Resistor, capacitor => Capacitor, inductor => Inductor,
        transformer => Transformer, source => Source, diode => Diode,
        transistor => Transistor, switch => Switch, ground => Ground,
        junction => Junction, port => Port, ic => Ic,
    );
    /// Add a wire or UML relation.
    #[must_use]
    pub fn wire(
        mut self,
        from: impl Into<Endpoint>,
        to: impl Into<Endpoint>,
        build: impl FnOnce(WireBuilder) -> WireBuilder,
    ) -> Self {
        self.ast
            .connections
            .push(build(WireBuilder::new(from.into(), to.into())).decl);
        self
    }
    /// Define a `subcircuit` block.
    #[must_use]
    pub fn subcircuit(
        mut self,
        name: impl Into<String>,
        build: impl FnOnce(SubcircuitBuilder) -> SubcircuitBuilder,
    ) -> Self {
        self.ast
            .subcircuits
            .push(build(SubcircuitBuilder::new(name)).decl);
        self
    }
    /// Instantiate a `subcircuit`.
    #[must_use]
    pub fn instance(
        mut self,
        subcircuit: impl Into<String>,
        id: impl Into<String>,
        build: impl FnOnce(InstanceBuilder) -> InstanceBuilder,
    ) -> Self {
        self.ast
            .instances
            .push(build(InstanceBuilder::new(subcircuit, id)).decl);
        self
    }
    /// Return the built [`SchematicAst`].
    #[must_use]
    pub fn build_ast(self) -> SchematicAst {
        self.ast
    }
    /// Borrow the underlying [`SchematicAst`].
    #[must_use]
    pub fn ast(&self) -> &SchematicAst {
        &self.ast
    }
    /// Emit canonical schemd DSL source.
    #[must_use]
    pub fn to_dsl(&self) -> String {
        self.ast.to_dsl()
    }
    /// Compile using the caller's [`Compiler`].
    pub fn compile_into<'a>(&'a self, compiler: &'a mut Compiler) -> Result<Document<'a>> {
        compiler.compile_ast(&self.ast, self.limits)
    }
    /// Compile and render a standalone `resvg`-compatible SVG.
    #[cfg(feature = "svg")]
    pub fn to_svg(&self) -> Result<String> {
        self.compile_into(&mut Compiler::default())?.to_svg()
    }
    /// Compile and render with [`RenderOptions`].
    #[cfg(feature = "svg")]
    pub fn render(&self, options: RenderOptions<'_>) -> Result<String> {
        self.compile_into(&mut Compiler::default())?.render(options)
    }
    /// Compile and render a `resvg`-compatible standalone SVG with `palette`.
    #[cfg(feature = "svg")]
    pub fn to_resvg_svg(&self, palette: Palette<'_>) -> Result<String> {
        self.compile_into(&mut Compiler::default())?
            .to_resvg_svg(palette)
    }
}

/// Fluent builder for one [`ComponentDecl`].
#[derive(Debug, Clone)]
pub struct ComponentBuilder {
    decl: ComponentDecl,
}

impl ComponentBuilder {
    /// Create a component builder for the given `kind` and identifier.
    #[must_use]
    pub fn new(kind: ComponentKind, id: impl Into<String>) -> Self {
        Self {
            decl: ComponentDecl {
                kind,
                id: id.into(),
                label: None,
                placement: Placement::Draft,
                color: Color::Semantic(SemanticColor::Slate),
                options: Vec::new(),
            },
        }
    }
    /// Set the component's value label.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.decl.label = Some(label.into());
        self
    }
    /// Place the component at explicit coordinates `(x, y)`.
    #[must_use]
    pub fn at(mut self, x: f64, y: f64) -> Self {
        self.decl.placement = Placement::At(Point { x, y });
        self
    }
    /// Mark the component for automatic draft placement.
    #[must_use]
    pub fn draft(mut self) -> Self {
        self.decl.placement = Placement::Draft;
        self
    }
    fn push_rel(mut self, rel: PlacementRelation) -> Self {
        match &mut self.decl.placement {
            Placement::Relative(list) => list.push(rel),
            slot => *slot = Placement::Relative(vec![rel]),
        }
        self
    }
    relatives!(right_of => RightOf: "right-of", left_of => LeftOf: "left-of", above => Above: "above", below => Below: "below");
    aligned_setters!(aligned_x => AlignedX: "Horizontally", aligned_y => AlignedY: "Vertically");
    /// Set the component's color.
    #[must_use]
    pub fn color(mut self, color: impl Into<Color>) -> Self {
        self.decl.color = color.into();
        self
    }
    /// Set a raw bracketed component option (`key=value`).
    #[must_use]
    pub fn option(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        let (key, value) = (key.into(), value.into());
        if let Some(pair) = self.decl.options.iter_mut().find(|(k, _)| *k == key) {
            pair.1 = value;
        } else {
            self.decl.options.push((key, value));
        }
        self
    }
    /// Enable `fit=wires` resizing for container/IC parts.
    #[must_use]
    pub fn fit_wires(self) -> Self {
        self.option("fit", "wires")
    }
    option_setters! {
        orientation: Orientation => "orientation";
        standard: Standard => "standard";
        labels: Labels => "labels";
        label_pos: LabelPosition => "label-pos";
        resistor_type: ResistorType => "type";
        capacitor_type: CapacitorType => "type";
        inductor_type: InductorType => "type";
        core: TransformerCore => "core";
        dots: TransformerDots => "dots";
        diode_type: DiodeType => "type";
        transistor_type: TransistorType => "type";
        enclosure: TransistorEnclosure => "enclosure";
        source_type: SourceType => "type";
        switch_type: SwitchType => "type";
        ground_style: GroundStyle => "style";
        amplifier_type: AmplifierType => "type";
    }
    u16_options! {
        width => "width";
        height => "height";
        inputs => "inputs";
        outputs => "outputs";
    }
    /// Set custom `ic` pins on `side`.
    #[must_use]
    pub fn ic_pins(self, side: &str, pins: &[&str]) -> Self {
        self.option(side, pins.join(","))
    }
}

macro_rules! wire_opt_setters {
    ($($name:ident : $ty:ty => $field:ident);+ $(;)?) => {$(
        #[doc = concat!("Set `", stringify!($name), "`.")]
        #[must_use]
        pub fn $name(mut self, value: $ty) -> Self {
            self.decl.$field = Some(value);
            self
        }
    )+};
}

macro_rules! wire_shortcuts {
    ($($name:ident => $method:ident($val:expr));+ $(;)?) => {$(
        #[doc = concat!("Use `", stringify!($name), "`.")]
        #[must_use]
        pub fn $name(self) -> Self {
            self.$method($val)
        }
    )+};
}

/// Fluent builder for one [`ConnectionDecl`].
#[derive(Debug, Clone)]
pub struct WireBuilder {
    decl: ConnectionDecl,
}

impl WireBuilder {
    /// Create a wire builder connecting `from` to `to`.
    #[must_use]
    pub fn new(from: Endpoint, to: Endpoint) -> Self {
        Self {
            decl: ConnectionDecl {
                from,
                to,
                color: Color::Semantic(SemanticColor::Blue),
                curve: Curve::Line,
                stroke: None,
                signal: None,
                relation: None,
                marker_start: None,
                marker_end: None,
                net: None,
                width: None,
                trunk: false,
                label: None,
            },
        }
    }
    /// Set the wire stroke color.
    #[must_use]
    pub fn color(mut self, color: impl Into<Color>) -> Self {
        self.decl.color = color.into();
        self
    }
    /// Set the routing [`Curve`] mode.
    #[must_use]
    pub fn curve(mut self, curve: Curve) -> Self {
        self.decl.curve = curve;
        self
    }
    wire_shortcuts! {
        ortho => curve(Curve::Ortho);
        line => curve(Curve::Line);
        bezier => curve(Curve::Bezier);
        dashed => stroke(Stroke::Dashed);
        solid => stroke(Stroke::Solid);
    }
    wire_opt_setters! {
        stroke: Stroke => stroke;
        signal: SignalKind => signal;
        relation: UmlRelation => relation;
        marker_start: Marker => marker_start;
        marker_end: Marker => marker_end;
        width: u16 => width;
    }
    /// Assign an explicit net name (`net=...`).
    #[must_use]
    pub fn net(mut self, name: impl Into<String>) -> Self {
        self.decl.net = Some(name.into());
        self
    }
    /// Mark this wire to branch from/into a shared trunk on the same net.
    #[must_use]
    pub fn trunk(mut self) -> Self {
        self.decl.trunk = true;
        self
    }
    /// Attach a wire callout label (`label=...`).
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.decl.label = Some(label.into());
        self
    }
}

reference_builder!(
    VoltageBuilder,
    Voltage,
    style,
    AnnotationStyle,
    Arrow,
    "voltage"
);
reference_builder!(
    CurrentBuilder,
    Current,
    position,
    AnnotationPosition,
    Mid,
    "current"
);
references!(SchematicBuilder.ast, SubcircuitBuilder.decl);

/// Fluent builder for one reusable [`SubcircuitDecl`].
#[derive(Debug, Clone)]
pub struct SubcircuitBuilder {
    decl: SubcircuitDecl,
}

impl SubcircuitBuilder {
    /// Create a new subcircuit block builder named `name`.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            decl: SubcircuitDecl {
                name: name.into(),
                params: Vec::new(),
                components: Vec::new(),
                instances: Vec::new(),
                connections: Vec::new(),
                annotations: Vec::new(),
                exposes: Vec::new(),
            },
        }
    }
    /// Declare a template parameter with an optional default value.
    #[must_use]
    pub fn param(mut self, name: impl Into<String>, default: Option<&str>) -> Self {
        self.decl
            .params
            .push((name.into(), default.map(str::to_owned)));
        self
    }
    /// Add an internal component inside this subcircuit.
    #[must_use]
    pub fn component(
        mut self,
        kind: ComponentKind,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.decl
            .components
            .push(build(ComponentBuilder::new(kind, id)).decl);
        self
    }
    /// Add an internal wire inside this subcircuit.
    #[must_use]
    pub fn wire(
        mut self,
        from: impl Into<Endpoint>,
        to: impl Into<Endpoint>,
        build: impl FnOnce(WireBuilder) -> WireBuilder,
    ) -> Self {
        self.decl
            .connections
            .push(build(WireBuilder::new(from.into(), to.into())).decl);
        self
    }
    /// Expose an internal `component.port` as `external_port`.
    #[must_use]
    pub fn expose(mut self, external_port: impl Into<String>, target: impl Into<Endpoint>) -> Self {
        self.decl
            .exposes
            .push((external_port.into(), target.into()));
        self
    }
}

/// Fluent builder for one [`SubcircuitInstance`].
#[derive(Debug, Clone)]
pub struct InstanceBuilder {
    decl: SubcircuitInstance,
}

impl InstanceBuilder {
    /// Create an instance builder for `subcircuit` with instance identifier `id`.
    #[must_use]
    pub fn new(subcircuit: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            decl: SubcircuitInstance {
                subcircuit: subcircuit.into(),
                id: id.into(),
                placement: Placement::Draft,
                params: Vec::new(),
            },
        }
    }
    /// Place this subcircuit instance at explicit origin coordinates `(x, y)`.
    #[must_use]
    pub fn at(mut self, x: f64, y: f64) -> Self {
        self.decl.placement = Placement::At(Point { x, y });
        self
    }
    /// Pass a parameter override (`name=value`) to the subcircuit instance.
    #[must_use]
    pub fn param(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.decl.params.push((name.into(), value.into()));
        self
    }
}
