//! The lines of a STEP file, from the parts of an assembly down to each edge

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt::{self, Display, Formatter, Write as _};

use feruscad_kernel::{Color, Placement, PointId, Table, V3};

use super::flat::{Anchor, FlatBody, FlatFace, decimals_for, steps_of};
use super::text::{Number, PLACE_DECIMALS, Quoted, TURN_DECIMALS, triple};
use super::write::{Node, Shape, ShapeForm, Shown};
use crate::PartName;

/// The number of a line, by which later lines name it
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Line(usize);

impl Display for Line {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Lines in brackets
struct List<'a>(&'a [Line]);

impl Display for List<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_char('(')?;
        for (i, id) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_char(',')?;
            }
            write!(f, "{id}")?;
        }
        f.write_char(')')
    }
}

/// What the assembly around a part names of it
#[derive(Clone, Copy)]
struct Product {
    definition: Line,
    shape: Line,
    origin: Line,
}

/// The lines that every shape names
struct Frame {
    product: Line,
    definition: Line,
    /// The units of every shape
    units: String,
}

/// The lines of a file while they are written
pub(super) struct Lines {
    out: String,
    last: usize,
    form: ShapeForm,
    /// Directions by their text, as parallel edges are common
    directions: HashMap<String, Line>,
    /// The vector along each direction
    vectors: HashMap<Line, Line>,
}

/// The lines for a corner. In the long form, one is for its place and one for the corner itself
#[derive(Clone, Copy)]
struct CornerLines {
    place: Line,
    corner: Line,
}

/// The lines for an edge and its direction
#[derive(Clone, Copy)]
struct EdgeLines {
    edge: Line,
    along: Line,
}

/// A body with the lines for its corners and edges, once they are written
struct BodyLines<'a> {
    body: &'a FlatBody,
    /// The color of the whole body
    whole: Option<Color>,
    corners: Table<PointId, Option<CornerLines>>,
    edges: HashMap<(PointId, PointId), EdgeLines>,
    /// The faces with another color than the body
    looks: Vec<(Line, Color)>,
}

/// The line of a finished body
struct BodyLine {
    id: Line,
    /// The faces with another color than the body
    looks: Vec<(Line, Color)>,
}

/// On which side of a shell its material is
#[derive(Clone, Copy, PartialEq, Eq)]
enum Facing {
    Outside,
    /// The shell of a hollow faces out of it, and the line around it turns it over
    Hollow,
}

/// Writes one line, with the arguments of `format!`
macro_rules! line {
    ($lines:expr, $($text:tt)*) => {
        $lines.line(format_args!($($text)*))
    };
}

// below the macro, as it uses it
mod exact;

impl Lines {
    /// The whole file. The same shapes give the same file on every day, so its date is no date
    pub(super) fn write(shapes: &[Shape], forms: &[ShapeForm], root: &Node) -> String {
        let name = match root {
            Node::Shape(i) => &shapes[*i].name,
            Node::Group { name, .. } => name,
        };
        let mut bodies = shapes
            .iter()
            .zip(forms)
            .flat_map(|(s, &f)| s.bodies.iter().map(move |b| b.shown(f)));
        let what = if bodies.any(|shown| matches!(shown, Shown::Exact(_))) {
            "solids"
        } else {
            "solids with flat faces"
        };
        let mut t = Self {
            out: format!(
                "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('{what}'),'2;1');\n\
                 FILE_NAME({},'1970-01-01T00:00:00',(''),(''),'FerusCAD','FerusCAD','');\n\
                 FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n",
                Quoted(&name.to_string())
            ),
            last: 0,
            form: ShapeForm::Edges,
            directions: HashMap::new(),
            vectors: HashMap::new(),
        };
        let frame = t.frame();
        let products: Vec<Product> = shapes
            .iter()
            .zip(forms)
            .map(|(s, &form)| t.part(s, form, &frame))
            .collect();
        t.node(root, &products, &frame);
        t.out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        t.out
    }

    /// Exact byte size of one shape serialized in `form`, used to pick flat-only compaction counts
    /// without repeatedly serializing the whole assembly
    pub(super) fn shape_size(shape: &Shape, form: ShapeForm) -> usize {
        let mut t = Self {
            out: String::new(),
            last: 0,
            form,
            directions: HashMap::new(),
            vectors: HashMap::new(),
        };
        let frame = t.frame();
        let before = t.out.len();
        t.part(shape, form, &frame);
        t.out.len() - before
    }

    fn line(&mut self, body: fmt::Arguments) -> Line {
        self.last += 1;
        let id = Line(self.last);
        writeln!(self.out, "{id}={body};").expect("a string takes every text");
        id
    }

    fn frame(&mut self) -> Frame {
        let app = line!(
            self,
            "APPLICATION_CONTEXT('core data for automotive mechanical design processes')"
        );
        line!(
            self,
            "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,{app})"
        );
        let product = line!(self, "PRODUCT_CONTEXT('',{app},'mechanical')");
        let definition = line!(
            self,
            "PRODUCT_DEFINITION_CONTEXT('part definition',{app},'design')"
        );
        let length = line!(self, "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
        let angle = line!(self, "(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
        let space = line!(
            self,
            "(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())"
        );
        // places within this are one, as `SLACK` says
        let slack = line!(
            self,
            "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.0E-07),{length},\
             'distance_accuracy_value','confusion accuracy')"
        );
        Frame {
            product,
            definition,
            units: format!(
                "GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT(({slack}))\
                 GLOBAL_UNIT_ASSIGNED_CONTEXT(({length},{angle},{space}))"
            ),
        }
    }

    fn point(&mut self, p: V3) -> Line {
        let place = triple(p, PLACE_DECIMALS);
        line!(self, "CARTESIAN_POINT('',{place})")
    }

    fn direction(&mut self, v: V3, decimals: usize) -> Line {
        let text = triple(v, decimals);
        if let Some(&id) = self.directions.get(&text) {
            return id;
        }
        let id = line!(self, "DIRECTION('',{text})");
        self.directions.insert(text, id);
        id
    }

    fn vector(&mut self, direction: Line) -> Line {
        if let Some(&id) = self.vectors.get(&direction) {
            return id;
        }
        let id = line!(self, "VECTOR('',{direction},1.)");
        self.vectors.insert(direction, id);
        id
    }

    fn axes(&mut self, place: Placement) -> Line {
        let map = place.map();
        let at = self.point(map.origin);
        let z = self.direction(map.z, TURN_DECIMALS);
        let x = self.direction(map.x, TURN_DECIMALS);
        line!(self, "AXIS2_PLACEMENT_3D('',{at},{z},{x})")
    }

    /// The space of one shape. Each has its own, since shapes in a common space would need no places
    fn space(&mut self, Frame { units, .. }: &Frame) -> Line {
        line!(
            self,
            "(GEOMETRIC_REPRESENTATION_CONTEXT(3){units}REPRESENTATION_CONTEXT('',''))"
        )
    }

    /// The entry of a part or group in the list of products. Gives its definition and its shape
    fn product(&mut self, name: &PartName, frame: &Frame) -> (Line, Line) {
        let name = name.to_string();
        let text = Quoted(&name);
        let product = line!(self, "PRODUCT({text},{text},'',({}))", frame.product);
        line!(
            self,
            "PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,({product}))"
        );
        let version = line!(self, "PRODUCT_DEFINITION_FORMATION('','',{product})");
        let definition = line!(
            self,
            "PRODUCT_DEFINITION('design','',{version},{})",
            frame.definition
        );
        let shown = line!(self, "PRODUCT_DEFINITION_SHAPE('','',{definition})");
        (definition, shown)
    }

    fn part(&mut self, s: &Shape, form: ShapeForm, frame: &Frame) -> Product {
        self.form = form;
        let (definition, shown) = self.product(&s.name, frame);
        let origin = self.axes(Placement::STILL);
        let name = s.name.to_string();
        let name = Quoted(&name);
        let mut items = vec![origin];
        let mut styles = Vec::new();
        for b in &s.bodies {
            items.push(self.body(&name, &b.shown(form), s.paint.color(), &mut styles));
        }
        let space = self.space(frame);
        let kind = match form {
            ShapeForm::Edges => "ADVANCED_BREP_SHAPE_REPRESENTATION",
            // the list of a `FACETED_BREP_SHAPE_REPRESENTATION` may have nothing else in it
            ShapeForm::Corners if s.bodies.iter().any(|b| b.shown(form).has_hollows()) => {
                "SHAPE_REPRESENTATION"
            }
            ShapeForm::Corners => "FACETED_BREP_SHAPE_REPRESENTATION",
        };
        let shape = line!(self, "{kind}({name},{},{space})", List(&items));
        line!(self, "SHAPE_DEFINITION_REPRESENTATION({shown},{shape})");
        if !styles.is_empty() {
            line!(
                self,
                "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',{},{space})",
                List(&styles)
            );
        }
        Product {
            definition,
            shape,
            origin,
        }
    }

    /// Writes what a node adds to the shapes
    fn node(&mut self, node: &Node, products: &[Product], frame: &Frame) -> Product {
        let (name, children) = match node {
            Node::Shape(i) => return products[*i],
            Node::Group { name, children } => (name, children),
        };
        let mut made = Vec::with_capacity(children.len());
        for c in children {
            made.push(self.node(&c.node, products, frame));
        }
        let (definition, shown) = self.product(name, frame);
        let origin = self.axes(Placement::STILL);
        let mut items = vec![origin];
        for c in children {
            items.push(self.axes(c.place));
        }
        let space = self.space(frame);
        let title = name.to_string();
        let shape = line!(
            self,
            "SHAPE_REPRESENTATION({},{},{space})",
            Quoted(&title),
            List(&items)
        );
        line!(self, "SHAPE_DEFINITION_REPRESENTATION({shown},{shape})");
        for (i, (child, product)) in children.iter().zip(made).enumerate() {
            let there = line!(
                self,
                "ITEM_DEFINED_TRANSFORMATION('','',{},{})",
                product.origin,
                items[i + 1]
            );
            let link = line!(
                self,
                "(REPRESENTATION_RELATIONSHIP('','',{},{shape})\
                 REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION({there})\
                 SHAPE_REPRESENTATION_RELATIONSHIP())",
                product.shape
            );
            let name = child.name.to_string();
            let used = line!(
                self,
                "NEXT_ASSEMBLY_USAGE_OCCURRENCE('{}',{},'',{definition},{},$)",
                i + 1,
                Quoted(&name),
                product.definition
            );
            let placed = line!(self, "PRODUCT_DEFINITION_SHAPE('','',{used})");
            line!(
                self,
                "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION({link},{placed})"
            );
        }
        Product {
            definition,
            shape,
            origin,
        }
    }

    /// The look of a color, for the lines that give it to a body or a face
    fn style(&mut self, c: Color) -> Line {
        let [red, green, blue] = [c.red, c.green, c.blue].map(|x| Number {
            value: f64::from(x) / 255.0,
            decimals: 6,
        });
        let color = line!(self, "COLOUR_RGB('',{red},{green},{blue})");
        let fill = line!(self, "FILL_AREA_STYLE_COLOUR('',{color})");
        let area = line!(self, "FILL_AREA_STYLE('',({fill}))");
        let surface = line!(self, "SURFACE_STYLE_FILL_AREA({area})");
        let side = line!(self, "SURFACE_SIDE_STYLE('',({surface}))");
        let usage = line!(self, "SURFACE_STYLE_USAGE(.BOTH.,{side})");
        line!(self, "PRESENTATION_STYLE_ASSIGNMENT(({usage}))")
    }

    /// A body with its colors
    fn body(
        &mut self,
        name: &Quoted,
        body: &Shown,
        base: Option<Color>,
        styles: &mut Vec<Line>,
    ) -> Line {
        // a body of one color needs it only once
        let whole = body.only_color().or(base);
        let BodyLine { id, looks } = match body {
            Shown::Flat(b) => self.flat_body(name, b, whole),
            Shown::Exact(b) => self.exact_body(name, b, whole),
        };
        let own = whole.map(|c| {
            let look = self.style(c);
            line!(self, "STYLED_ITEM('color',({look}),{id})")
        });
        styles.extend(own);
        let mut known: HashMap<Color, Line> = HashMap::new();
        for (face, color) in looks {
            let look = match known.entry(color) {
                Entry::Occupied(found) => *found.get(),
                Entry::Vacant(empty) => *empty.insert(self.style(color)),
            };
            styles.push(match own {
                Some(item) => line!(
                    self,
                    "OVER_RIDING_STYLED_ITEM('overriding color',({look}),{face},{item})"
                ),
                None => line!(self, "STYLED_ITEM('color',({look}),{face})"),
            });
        }
        id
    }

    fn flat_body(&mut self, name: &Quoted, body: &FlatBody, whole: Option<Color>) -> BodyLine {
        let mut b = BodyLines {
            body,
            whole,
            corners: Table::filled(body.points.len(), None),
            edges: HashMap::new(),
            looks: Vec::new(),
        };
        let outside = self.shell(&mut b, &body.outside, Facing::Outside);
        let mut hollows = Vec::new();
        for hollow in &body.hollows {
            let shell = self.shell(&mut b, hollow, Facing::Hollow);
            hollows.push(line!(self, "ORIENTED_CLOSED_SHELL('',*,{shell},.F.)"));
        }
        let id = match self.form {
            // the format also has a line that is this and a `FACETED_BREP` in one, but Open CASCADE
            // loses the hollows of that
            _ if !hollows.is_empty() => {
                line!(self, "BREP_WITH_VOIDS({name},{outside},{})", List(&hollows))
            }
            ShapeForm::Edges => line!(self, "MANIFOLD_SOLID_BREP({name},{outside})"),
            ShapeForm::Corners => line!(self, "FACETED_BREP({name},{outside})"),
        };
        BodyLine { id, looks: b.looks }
    }

    fn shell(&mut self, b: &mut BodyLines, faces: &[FlatFace], facing: Facing) -> Line {
        let mut ids = Vec::with_capacity(faces.len());
        for f in faces {
            let id = self.face(b, f, facing);
            if f.color != b.whole
                && let Some(color) = f.color
            {
                b.looks.push((id, color));
            }
            ids.push(id);
        }
        line!(self, "CLOSED_SHELL('',{})", List(&ids))
    }

    fn face(&mut self, b: &mut BodyLines, f: &FlatFace, facing: Facing) -> Line {
        let mut bounds = Vec::with_capacity(1 + f.holes.len());
        for (i, walk) in std::iter::once(&f.outline).chain(&f.holes).enumerate() {
            let mut walk = walk.clone();
            if facing == Facing::Hollow {
                walk.reverse();
            }
            let around = match self.form {
                ShapeForm::Edges => self.edge_loop(b, &walk),
                ShapeForm::Corners => self.corner_loop(b, &walk),
            };
            let kind = if i == 0 {
                "FACE_OUTER_BOUND"
            } else {
                "FACE_BOUND"
            };
            bounds.push(line!(self, "{kind}('',{around},.T.)"));
        }
        let bounds = List(&bounds);
        let at = match f.at {
            Anchor::Corner(p) => self.corner(b, p).place,
            Anchor::Place(p) => self.point(p),
        };
        let outward = match facing {
            Facing::Outside => f.outward,
            Facing::Hollow => f.outward * -1.0,
        };
        let z = self.direction(outward, f.decimals);
        match self.form {
            ShapeForm::Edges => {
                // the direction of an edge lies in the plane, so it can name the x axis of it too
                let x = self.edge(b, f.outline[0], f.outline[1]).along;
                let axes = line!(self, "AXIS2_PLACEMENT_3D('',{at},{z},{x})");
                let plane = line!(self, "PLANE('',{axes})");
                line!(self, "ADVANCED_FACE('',{bounds},{plane},.T.)")
            }
            ShapeForm::Corners => {
                let axes = line!(self, "AXIS2_PLACEMENT_3D('',{at},{z},$)");
                let plane = line!(self, "PLANE('',{axes})");
                line!(self, "FACE_SURFACE('',{bounds},{plane},.T.)")
            }
        }
    }

    fn corner(&mut self, b: &mut BodyLines, p: PointId) -> CornerLines {
        if let Some(known) = b.corners[p] {
            return known;
        }
        let place = self.point(b.body.points[p]);
        let corner = match self.form {
            ShapeForm::Edges => line!(self, "VERTEX_POINT('',{place})"),
            ShapeForm::Corners => place,
        };
        let made = CornerLines { place, corner };
        b.corners[p] = Some(made);
        made
    }

    /// The lines for an edge and its direction. It runs from its corner with the lower number,
    /// whichever way a face goes
    fn edge(&mut self, b: &mut BodyLines, from: PointId, to: PointId) -> EdgeLines {
        let ends = (from.min(to), from.max(to));
        if let Some(&known) = b.edges.get(&ends) {
            return known;
        }
        let start = self.corner(b, ends.0);
        let end = self.corner(b, ends.1);
        let way = b.body.points[ends.1] - b.body.points[ends.0];
        let along = self.direction(way.unit(), decimals_for(way.len()));
        let vector = self.vector(along);
        let line = line!(self, "LINE('',{},{vector})", start.place);
        let edge = line!(
            self,
            "EDGE_CURVE('',{},{},{line},.T.)",
            start.corner,
            end.corner
        );
        let made = EdgeLines { edge, along };
        b.edges.insert(ends, made);
        made
    }

    fn edge_loop(&mut self, b: &mut BodyLines, walk: &[PointId]) -> Line {
        let mut ids = Vec::with_capacity(walk.len());
        for (from, to) in steps_of(walk) {
            let edge = self.edge(b, from, to).edge;
            let way = if from < to { ".T." } else { ".F." };
            ids.push(line!(self, "ORIENTED_EDGE('',*,*,{edge},{way})"));
        }
        line!(self, "EDGE_LOOP('',{})", List(&ids))
    }

    fn corner_loop(&mut self, b: &mut BodyLines, walk: &[PointId]) -> Line {
        let ids: Vec<Line> = walk.iter().map(|&p| self.corner(b, p).place).collect();
        line!(self, "POLY_LOOP('',{})", List(&ids))
    }
}
