//! Ergonomic fluent Builder API for constructing typed schemd diagrams in Rust.

use super::ast::*;
use super::*;

/// Fluent builder for constructing a typed [`SchematicAst`], DSL source,
/// compiled [`Document`], or rendered SVG.
#[derive(Debug, Clone, Default)]
pub struct SchematicBuilder {
    ast: SchematicAst,
    limits: Limits,
}

impl SchematicBuilder {
    /// Create a new builder with default options (`bounds="auto"`, IEEE standard, `labels="both"`).
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.ast.title = title.into();
        self
    }

    pub fn bounds(mut self, width: u32, height: u32) -> Self {
        self.ast.bounds = Some((width, height));
        self
    }

    pub fn auto_bounds(mut self) -> Self {
        self.ast.bounds = None;
        self
    }

    pub fn standard(mut self, standard: Standard) -> Self {
        self.ast.standard = standard;
        self
    }

    pub fn labels(mut self, labels: Labels) -> Self {
        self.ast.labels = labels;
        self
    }

    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Add any component kind using a fluent [`ComponentBuilder`].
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

    pub fn resistor(
        self,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.component(ComponentKind::Resistor, id, build)
    }

    pub fn capacitor(
        self,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.component(ComponentKind::Capacitor, id, build)
    }

    pub fn inductor(
        self,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.component(ComponentKind::Inductor, id, build)
    }

    pub fn transformer(
        self,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.component(ComponentKind::Transformer, id, build)
    }

    pub fn source(
        self,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.component(ComponentKind::Source, id, build)
    }

    pub fn diode(
        self,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.component(ComponentKind::Diode, id, build)
    }

    pub fn transistor(
        self,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.component(ComponentKind::Transistor, id, build)
    }

    pub fn switch(
        self,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.component(ComponentKind::Switch, id, build)
    }

    pub fn ground(
        self,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.component(ComponentKind::Ground, id, build)
    }

    pub fn junction(
        self,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.component(ComponentKind::Junction, id, build)
    }

    pub fn port(
        self,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.component(ComponentKind::Port, id, build)
    }

    pub fn ic(
        self,
        id: impl Into<String>,
        build: impl FnOnce(ComponentBuilder) -> ComponentBuilder,
    ) -> Self {
        self.component(ComponentKind::Ic, id, build)
    }

    /// Add a wire or UML relation between two endpoints.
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
    pub fn build_ast(self) -> SchematicAst {
        self.ast
    }

    /// Borrow the underlying typed [`SchematicAst`].
    pub fn ast(&self) -> &SchematicAst {
        &self.ast
    }

    /// Emit canonical schemd DSL source text.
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

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.decl.label = Some(label.into());
        self
    }

    pub fn at(mut self, x: f64, y: f64) -> Self {
        self.decl.placement = Placement::At(Point { x, y });
        self
    }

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

    pub fn right_of(self, target: impl Into<String>, gap: Option<f64>) -> Self {
        self.push_rel(PlacementRelation {
            kind: PlacementKind::RightOf,
            target: target.into(),
            port: None,
            gap,
            own_port: None,
        })
    }

    pub fn left_of(self, target: impl Into<String>, gap: Option<f64>) -> Self {
        self.push_rel(PlacementRelation {
            kind: PlacementKind::LeftOf,
            target: target.into(),
            port: None,
            gap,
            own_port: None,
        })
    }

    pub fn above(self, target: impl Into<String>, gap: Option<f64>) -> Self {
        self.push_rel(PlacementRelation {
            kind: PlacementKind::Above,
            target: target.into(),
            port: None,
            gap,
            own_port: None,
        })
    }

    pub fn below(self, target: impl Into<String>, gap: Option<f64>) -> Self {
        self.push_rel(PlacementRelation {
            kind: PlacementKind::Below,
            target: target.into(),
            port: None,
            gap,
            own_port: None,
        })
    }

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

    pub fn color(mut self, color: impl Into<Color>) -> Self {
        self.decl.color = color.into();
        self
    }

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

    pub fn orientation(self, orientation: Orientation) -> Self {
        self.option("orientation", orientation.as_str())
    }

    pub fn standard(self, standard: Standard) -> Self {
        self.option(
            "standard",
            match standard {
                Standard::Ieee => "ieee",
                Standard::Iec => "iec",
            },
        )
    }

    pub fn labels(self, labels: Labels) -> Self {
        self.option(
            "labels",
            match labels {
                Labels::Both => "both",
                Labels::Id => "id",
                Labels::Value => "value",
                Labels::None => "none",
            },
        )
    }

    pub fn label_pos(self, pos: LabelPosition) -> Self {
        self.option("label-pos", pos.as_str())
    }

    pub fn fit_wires(self) -> Self {
        self.option("fit", "wires")
    }

    pub fn resistor_type(self, ty: ResistorType) -> Self {
        self.option("type", ty.as_str())
    }

    pub fn capacitor_type(self, ty: CapacitorType) -> Self {
        self.option("type", ty.as_str())
    }

    pub fn inductor_type(self, ty: InductorType) -> Self {
        self.option("type", ty.as_str())
    }

    pub fn core(self, core: TransformerCore) -> Self {
        self.option("core", core.as_str())
    }

    pub fn dots(self, dots: TransformerDots) -> Self {
        self.option("dots", dots.as_str())
    }

    pub fn diode_type(self, ty: DiodeType) -> Self {
        self.option("type", ty.as_str())
    }

    pub fn transistor_type(self, ty: TransistorType) -> Self {
        self.option("type", ty.as_str())
    }

    pub fn source_type(self, ty: SourceType) -> Self {
        self.option("type", ty.as_str())
    }

    pub fn switch_type(self, ty: SwitchType) -> Self {
        self.option("type", ty.as_str())
    }

    pub fn ground_style(self, style: GroundStyle) -> Self {
        self.option("style", style.as_str())
    }

    pub fn amplifier_type(self, ty: AmplifierType) -> Self {
        self.option("type", ty.as_str())
    }

    pub fn width(self, width: u16) -> Self {
        self.option("width", width.to_string())
    }

    pub fn height(self, height: u16) -> Self {
        self.option("height", height.to_string())
    }

    pub fn inputs(self, inputs: u16) -> Self {
        self.option("inputs", inputs.to_string())
    }

    pub fn outputs(self, outputs: u16) -> Self {
        self.option("outputs", outputs.to_string())
    }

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

    pub fn color(mut self, color: impl Into<Color>) -> Self {
        self.decl.color = color.into();
        self
    }

    pub fn curve(mut self, curve: Curve) -> Self {
        self.decl.curve = curve;
        self
    }

    pub fn ortho(self) -> Self {
        self.curve(Curve::Ortho)
    }

    pub fn line(self) -> Self {
        self.curve(Curve::Line)
    }

    pub fn bezier(self) -> Self {
        self.curve(Curve::Bezier)
    }

    pub fn stroke(mut self, stroke: Stroke) -> Self {
        self.decl.stroke = Some(stroke);
        self
    }

    pub fn dashed(self) -> Self {
        self.stroke(Stroke::Dashed)
    }

    pub fn solid(self) -> Self {
        self.stroke(Stroke::Solid)
    }

    pub fn signal(mut self, signal: SignalKind) -> Self {
        self.decl.signal = Some(signal);
        self
    }

    pub fn relation(mut self, relation: UmlRelation) -> Self {
        self.decl.relation = Some(relation);
        self
    }

    pub fn marker_start(mut self, marker: Marker) -> Self {
        self.decl.marker_start = Some(marker);
        self
    }

    pub fn marker_end(mut self, marker: Marker) -> Self {
        self.decl.marker_end = Some(marker);
        self
    }

    pub fn net(mut self, name: impl Into<String>) -> Self {
        self.decl.net = Some(name.into());
        self
    }

    pub fn width(mut self, width: u16) -> Self {
        self.decl.width = Some(width);
        self
    }

    pub fn trunk(mut self) -> Self {
        self.decl.trunk = true;
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.decl.label = Some(label.into());
        self
    }
}

/// Fluent builder for one reusable [`SubcircuitDecl`].
#[derive(Debug, Clone)]
pub struct SubcircuitBuilder {
    decl: SubcircuitDecl,
}

impl SubcircuitBuilder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            decl: SubcircuitDecl {
                name: name.into(),
                params: Vec::new(),
                components: Vec::new(),
                instances: Vec::new(),
                connections: Vec::new(),
                exposes: Vec::new(),
            },
        }
    }

    pub fn param(mut self, name: impl Into<String>, default: Option<&str>) -> Self {
        self.decl
            .params
            .push((name.into(), default.map(str::to_owned)));
        self
    }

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

    pub fn at(mut self, x: f64, y: f64) -> Self {
        self.decl.placement = Placement::At(Point { x, y });
        self
    }

    pub fn param(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.decl.params.push((name.into(), value.into()));
        self
    }
}
