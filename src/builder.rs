//! Ergonomic fluent Builder API for constructing typed schemd diagrams in Rust.

use super::ast::*;
use super::*;

macro_rules! add_part {
    ($name:ident, $kind:ident) => {
        #[doc = concat!("Add a `", stringify!($name), "` component.")]
        #[must_use]
        pub fn $name(
            self,
            id: impl Into<String>,
            build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
        ) -> Self {
            self.component(ComponentKind::$kind, id, build)
        }
    };
}

macro_rules! relative {
    ($name:ident, $kind:ident, $dsl:literal) => {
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
    };
}

macro_rules! references {
    ($($owner:ident . $field:ident),+) => {$(
        impl $owner {
            /// Add a voltage reference that is positive at `from` and negative at `to`.
            #[must_use]
            pub fn voltage(
                mut self,
                from: impl Into<Endpoint>,
                to: impl Into<Endpoint>,
                build: impl FnOnce(VoltageBuilder) -> VoltageBuilder,
            ) -> Self {
                let b = build(VoltageBuilder::new(from.into(), to.into()));
                self.$field.annotations.push(b.decl);
                self
            }

            /// Add a current reference that points from `from` to `to`.
            #[must_use]
            pub fn current(
                mut self,
                from: impl Into<Endpoint>,
                to: impl Into<Endpoint>,
                build: impl FnOnce(CurrentBuilder) -> CurrentBuilder,
            ) -> Self {
                let b = build(CurrentBuilder::new(from.into(), to.into()));
                self.$field.annotations.push(b.decl);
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
macro_rules! option_setter {
    ($name:ident, $ty:ty, $option:literal, $doc:literal) => {
        #[doc = $doc]
        #[must_use]
        pub fn $name(self, value: $ty) -> Self {
            self.option($option, value.as_str())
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
    /// Create a new builder with default options (`bounds="auto"`, IEEE standard, `labels="both"`).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the accessible schematic `<title>`.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.ast.title = title.into();
        self
    }

    /// Set explicit fixed sheet dimensions `(width, height)`.
    #[must_use]
    pub fn bounds(mut self, width: u32, height: u32) -> Self {
        self.ast.bounds = Some((width, height));
        self
    }

    /// Compute sheet bounds automatically around all components and wires.
    #[must_use]
    pub fn auto_bounds(mut self) -> Self {
        self.ast.bounds = None;
        self
    }

    /// Set the schematic drafting standard (`ieee` or `iec`).
    #[must_use]
    pub fn standard(mut self, standard: Standard) -> Self {
        self.ast.standard = standard;
        self
    }

    /// Set the global label visibility mode.
    #[must_use]
    pub fn labels(mut self, labels: Labels) -> Self {
        self.ast.labels = labels;
        self
    }

    /// Set custom resource [`Limits`] used when compiling this builder.
    #[must_use]
    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Add any component kind using a fluent [`ComponentBuilder`].
    #[must_use]
    pub fn component(
        mut self,
        kind: ComponentKind,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        let b = build(ComponentBuilder::new(kind, id));
        self.ast.components.push(b.decl);
        self
    }

    add_part!(resistor, Resistor);
    add_part!(capacitor, Capacitor);
    add_part!(inductor, Inductor);
    add_part!(transformer, Transformer);
    add_part!(source, Source);
    add_part!(diode, Diode);
    add_part!(transistor, Transistor);
    add_part!(switch, Switch);
    add_part!(ground, Ground);
    add_part!(junction, Junction);
    add_part!(port, Port);
    add_part!(ic, Ic);

    /// Add a wire or UML relation between two endpoints.
    #[must_use]
    pub fn wire(
        mut self,
        from: impl Into<Endpoint>,
        to: impl Into<Endpoint>,
        build: impl FnOnce(WireBuilder) -> WireBuilder,
    ) -> Self {
        let b = build(WireBuilder::new(from.into(), to.into()));
        self.ast.connections.push(b.decl);
        self
    }

    /// Define a reusable `subcircuit` block.
    #[must_use]
    pub fn subcircuit(
        mut self,
        name: impl Into<String>,
        build: impl FnOnce(SubcircuitBuilder) -> SubcircuitBuilder,
    ) -> Self {
        let b = build(SubcircuitBuilder::new(name));
        self.ast.subcircuits.push(b.decl);
        self
    }

    /// Instantiate a previously defined `subcircuit`.
    #[must_use]
    pub fn instance(
        mut self,
        subcircuit: impl Into<String>,
        id: impl Into<String>,
        build: impl FnOnce(InstanceBuilder) -> InstanceBuilder,
    ) -> Self {
        let b = build(InstanceBuilder::new(subcircuit, id));
        self.ast.instances.push(b.decl);
        self
    }

    /// Finish building and return the typed [`SchematicAst`].
    #[must_use]
    pub fn build_ast(self) -> SchematicAst {
        self.ast
    }

    /// Borrow the underlying typed [`SchematicAst`].
    #[must_use]
    pub fn ast(&self) -> &SchematicAst {
        &self.ast
    }

    /// Emit canonical schemd DSL source text.
    #[must_use]
    pub fn to_dsl(&self) -> String {
        self.ast.to_dsl()
    }

    /// Compile this diagram using the caller's reusable [`Compiler`].
    pub fn compile_into<'a>(&'a self, compiler: &'a mut Compiler) -> Result<Document<'a>> {
        compiler.compile_ast(&self.ast, self.limits)
    }

    /// Compile and render a standalone `resvg`-compatible SVG using the default light palette.
    #[cfg(feature = "svg")]
    pub fn to_svg(&self) -> Result<String> {
        let mut compiler = Compiler::default();
        let doc = self.compile_into(&mut compiler)?;
        doc.to_svg()
    }

    /// Compile and render with explicit [`RenderOptions`].
    #[cfg(feature = "svg")]
    pub fn render(&self, options: RenderOptions<'_>) -> Result<String> {
        let mut compiler = Compiler::default();
        let doc = self.compile_into(&mut compiler)?;
        doc.render(options)
    }

    /// Compile and render a strictly `resvg` / `usvg`-compatible standalone SVG with the given [`Palette`].
    #[cfg(feature = "svg")]
    pub fn to_resvg_svg(&self, palette: Palette<'_>) -> Result<String> {
        let mut compiler = Compiler::default();
        let doc = self.compile_into(&mut compiler)?;
        doc.to_resvg_svg(palette)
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

    relative!(right_of, RightOf, "right-of");
    relative!(left_of, LeftOf, "left-of");
    relative!(above, Above, "above");
    relative!(below, Below, "below");

    /// Horizontally align this component (or `own_port`) with `target` (or `port`).
    #[must_use]
    pub fn aligned_x(
        self,
        target: impl Into<String>,
        port: Option<&str>,
        own_port: Option<&str>,
    ) -> Self {
        self.push_rel(PlacementRelation {
            kind: PlacementKind::AlignedX,
            target: target.into(),
            port: port.map(str::to_owned),
            gap: None,
            own_port: own_port.map(str::to_owned),
        })
    }

    /// Vertically align this component (or `own_port`) with `target` (or `port`).
    #[must_use]
    pub fn aligned_y(
        self,
        target: impl Into<String>,
        port: Option<&str>,
        own_port: Option<&str>,
    ) -> Self {
        self.push_rel(PlacementRelation {
            kind: PlacementKind::AlignedY,
            target: target.into(),
            port: port.map(str::to_owned),
            gap: None,
            own_port: own_port.map(str::to_owned),
        })
    }

    /// Set the component's color.
    #[must_use]
    pub fn color(mut self, color: impl Into<Color>) -> Self {
        self.decl.color = color.into();
        self
    }

    /// Set a raw bracketed component option (`key=value`).
    #[must_use]
    pub fn option(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        let key = key.into();
        let value = value.into();
        if let Some(pair) = self.decl.options.iter_mut().find(|(k, _)| *k == key) {
            pair.1 = value;
        } else {
            self.decl.options.push((key, value));
        }
        self
    }

    option_setter!(
        orientation,
        Orientation,
        "orientation",
        "Set the component quarter-turn orientation."
    );
    option_setter!(
        standard,
        Standard,
        "standard",
        "Override the drafting standard (`ieee` or `iec`) for this component."
    );
    option_setter!(
        labels,
        Labels,
        "labels",
        "Override label visibility for this component."
    );
    option_setter!(
        label_pos,
        LabelPosition,
        "label-pos",
        "Override label anchor position around the component body."
    );

    /// Enable `fit=wires` resizing for container/IC parts.
    #[must_use]
    pub fn fit_wires(self) -> Self {
        self.option("fit", "wires")
    }

    option_setter!(
        resistor_type,
        ResistorType,
        "type",
        "Set `type=...` for a `resistor`."
    );
    option_setter!(
        capacitor_type,
        CapacitorType,
        "type",
        "Set `type=...` for a `capacitor`."
    );
    option_setter!(
        inductor_type,
        InductorType,
        "type",
        "Set `type=...` for an `inductor`."
    );
    option_setter!(
        core,
        TransformerCore,
        "core",
        "Set `core=...` for a two-winding `transformer`."
    );
    option_setter!(
        dots,
        TransformerDots,
        "dots",
        "Set `dots=...` for a two-winding `transformer`."
    );
    option_setter!(
        diode_type,
        DiodeType,
        "type",
        "Set `type=...` for a `diode`."
    );
    option_setter!(
        transistor_type,
        TransistorType,
        "type",
        "Set `type=...` for a `transistor`."
    );
    option_setter!(
        source_type,
        SourceType,
        "type",
        "Set `type=...` for a `source`."
    );
    option_setter!(
        switch_type,
        SwitchType,
        "type",
        "Set `type=...` for a `switch`."
    );
    option_setter!(
        ground_style,
        GroundStyle,
        "style",
        "Set `style=...` for a `ground` symbol."
    );
    option_setter!(
        amplifier_type,
        AmplifierType,
        "type",
        "Set `type=...` for an `amplifier`."
    );

    /// Set explicit width option (`width=...`).
    #[must_use]
    pub fn width(self, width: u16) -> Self {
        self.option("width", width.to_string())
    }

    /// Set explicit height option (`height=...`).
    #[must_use]
    pub fn height(self, height: u16) -> Self {
        self.option("height", height.to_string())
    }

    /// Set gate/block input count (`inputs=...`).
    #[must_use]
    pub fn inputs(self, inputs: u16) -> Self {
        self.option("inputs", inputs.to_string())
    }

    /// Set block output count (`outputs=...`).
    #[must_use]
    pub fn outputs(self, outputs: u16) -> Self {
        self.option("outputs", outputs.to_string())
    }

    /// Define custom `ic` pins on a side (`left`, `right`, `top`, or `bottom`).
    #[must_use]
    pub fn ic_pins(self, side: &str, pins: &[&str]) -> Self {
        self.option(side, pins.join(","))
    }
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

    /// Route orthogonally with obstacle avoidance and bridges (`ortho`).
    #[must_use]
    pub fn ortho(self) -> Self {
        self.curve(Curve::Ortho)
    }

    /// Draw as a direct straight segment (`line`).
    #[must_use]
    pub fn line(self) -> Self {
        self.curve(Curve::Line)
    }

    /// Draw as a smooth cubic Bézier curve (`bezier`).
    #[must_use]
    pub fn bezier(self) -> Self {
        self.curve(Curve::Bezier)
    }

    /// Set the stroke style (`solid` or `dashed`).
    #[must_use]
    pub fn stroke(mut self, stroke: Stroke) -> Self {
        self.decl.stroke = Some(stroke);
        self
    }

    /// Render the wire with a dashed stroke.
    #[must_use]
    pub fn dashed(self) -> Self {
        self.stroke(Stroke::Dashed)
    }

    /// Render the wire with a solid stroke.
    #[must_use]
    pub fn solid(self) -> Self {
        self.stroke(Stroke::Solid)
    }

    /// Set the signal domain (`electrical`, `digital`, `quantum`, or `classical`).
    #[must_use]
    pub fn signal(mut self, signal: SignalKind) -> Self {
        self.decl.signal = Some(signal);
        self
    }

    /// Set a UML relationship kind.
    #[must_use]
    pub fn relation(mut self, relation: UmlRelation) -> Self {
        self.decl.relation = Some(relation);
        self
    }

    /// Set the start-endpoint marker.
    #[must_use]
    pub fn marker_start(mut self, marker: Marker) -> Self {
        self.decl.marker_start = Some(marker);
        self
    }

    /// Set the end-endpoint marker.
    #[must_use]
    pub fn marker_end(mut self, marker: Marker) -> Self {
        self.decl.marker_end = Some(marker);
        self
    }

    /// Assign an explicit net name (`net=...`).
    #[must_use]
    pub fn net(mut self, name: impl Into<String>) -> Self {
        self.decl.net = Some(name.into());
        self
    }

    /// Assign a bus width (`width=...`).
    #[must_use]
    pub fn width(mut self, width: u16) -> Self {
        self.decl.width = Some(width);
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
