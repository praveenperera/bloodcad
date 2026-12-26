//! Writes small STEP files the way a CAD program does, with exact round faces

use std::fmt::{Display, Write as _};

use feruscad_files::{ImportError, StepModel, read_step};
use feruscad_kernel::Tolerance;

pub const MILLI: &str = "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))";
const RADIAN: &str = "(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))";

/// The number of a record, which shows itself as a link
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link(pub usize);

impl Display for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Links with commas between them
pub fn row(links: &[Link]) -> String {
    let links: Vec<String> = links.iter().map(Link::to_string).collect();
    links.join(",")
}

/// The records of a file
#[derive(Clone, Default)]
pub struct Sample {
    records: Vec<String>,
}

/// A part with a name, as the assembly names it and as a list of shapes
#[derive(Clone, Copy)]
pub struct Part {
    pub definition: Link,
    pub shapes: Link,
}

impl Sample {
    pub fn add(&mut self, record: impl Into<String>) -> Link {
        self.records.push(record.into());
        Link(self.records.len())
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn get(&self, link: Link) -> &str {
        &self.records[link.0 - 1]
    }

    pub fn set(&mut self, link: Link, record: impl Into<String>) {
        self.records[link.0 - 1] = record.into();
    }

    /// The records that start with a word, in the order of the file
    pub fn all(&self, word: &str) -> Vec<Link> {
        let numbered = self.records.iter().enumerate();
        let found = numbered.filter(|(_, r)| {
            let rest = r.strip_prefix(word);
            rest.is_some_and(|rest| rest.starts_with('('))
        });
        found.map(|(i, _)| Link(i + 1)).collect()
    }

    pub fn point(&mut self, x: f64, y: f64, z: f64) -> Link {
        self.add(format!("CARTESIAN_POINT('',({x:?}E0,{y:?}E0,{z:?}E0))"))
    }

    pub fn direction(&mut self, along: &str) -> Link {
        self.add(format!("DIRECTION('',({along}))"))
    }

    fn corner(&mut self, x: f64, y: f64, z: f64) -> Link {
        let p = self.point(x, y, z);
        self.add(format!("VERTEX_POINT('',{p})"))
    }

    /// A place with the directions of the file
    pub fn frame(&mut self, at: [f64; 3]) -> Link {
        self.turned_frame(at, "0.,0.,1.", "1.,0.,0.")
    }

    /// A place whose z axis points along `z` and x axis along `x`
    pub fn turned_frame(&mut self, [x, y, z]: [f64; 3], up: &str, side: &str) -> Link {
        let p = self.point(x, y, z);
        let (up, side) = (self.direction(up), self.direction(side));
        self.add(format!("AXIS2_PLACEMENT_3D('',{p},{up},{side})"))
    }

    fn face(&mut self, surface: Link, outline: &[Link]) -> Link {
        let ring = self.add(format!("EDGE_LOOP('',({}))", row(outline)));
        let bound = self.add(format!("FACE_BOUND('',{ring},.T.)"));
        self.add(format!("ADVANCED_FACE('',({bound}),{surface},.T.)"))
    }

    fn along(&mut self, edge: Link, forward: bool) -> Link {
        let sense = if forward { "T" } else { "F" };
        self.add(format!("ORIENTED_EDGE('',*,*,{edge},.{sense}.)"))
    }

    /// A round bar that stands on z = 0
    pub fn bar(&mut self, name: &str, radius: f64, height: f64) -> Link {
        self.any_bar(name, [radius, radius], [0.0, height], None)
    }

    /// A round bar with another surface than its cylinder
    pub fn bar_with(&mut self, name: &str, radius: f64, height: f64, side: &str) -> Link {
        self.any_bar(name, [radius, radius], [0.0, height], Some(side))
    }

    /// A round bar with a radius at each end, from one height to another
    pub fn any_bar(
        &mut self,
        name: &str,
        [radius, end]: [f64; 2],
        [floor, roof]: [f64; 2],
        side: Option<&str>,
    ) -> Link {
        let (low, high) = (self.corner(radius, 0.0, floor), self.corner(end, 0.0, roof));
        let bottom = [0.0, 0.0, floor];
        let (floor, roof) = (self.frame(bottom), self.frame([0.0, 0.0, roof]));
        let c = self.add(format!("CIRCLE('',{floor},{radius:?}E0)"));
        let d = self.add(format!("CIRCLE('',{roof},{end:?}E0)"));
        let under = self.add(format!("EDGE_CURVE('',{low},{low},{c},.T.)"));
        let over = self.add(format!("EDGE_CURVE('',{high},{high},{d},.T.)"));
        let foot = self.point(radius, 0.0, bottom[2]);
        let up = self.direction("0.,0.,1.");
        let pull = self.add(format!("VECTOR('',{up},1.)"));
        let line = self.add(format!("LINE('',{foot},{pull})"));
        let seam = self.add(format!("EDGE_CURVE('',{low},{high},{line},.T.)"));
        let down = self.turned_frame(bottom, "0.,0.,-1.", "1.,0.,0.");
        let (p, q) = (
            self.add(format!("PLANE('',{down})")),
            self.add(format!("PLANE('',{roof})")),
        );
        let cylinder = format!("CYLINDRICAL_SURFACE('',{floor},{radius:?}E0)");
        let wall = self.add(side.unwrap_or(&cylinder));
        let (a, b) = (self.along(under, false), self.along(over, true));
        let round = [(under, true), (seam, true), (over, false), (seam, false)]
            .map(|(edge, forward)| self.along(edge, forward));
        let faces = [
            self.face(p, &[a]),
            self.face(q, &[b]),
            self.face(wall, &round),
        ];
        let shell = self.add(format!("CLOSED_SHELL('',({}))", row(&faces)));
        self.add(format!("MANIFOLD_SOLID_BREP('{name}',{shell})"))
    }

    pub fn context(&mut self) -> Link {
        self.context_in(MILLI)
    }

    /// What a list of shapes counts in
    pub fn context_in(&mut self, length: &str) -> Link {
        let (l, a) = (self.add(length), self.add(RADIAN));
        self.add(format!(
            "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT(({l},{a}))\
             REPRESENTATION_CONTEXT('',''))"
        ))
    }

    /// A part with a name whose shape is a list of bodies
    pub fn part(&mut self, name: &str, items: &[Link], context: Link) -> Part {
        self.part_as("ADVANCED_BREP_SHAPE_REPRESENTATION", name, items, context)
    }

    /// A part with a name and another kind of list
    pub fn part_as(&mut self, kind: &str, name: &str, items: &[Link], context: Link) -> Part {
        let shapes = self.add(format!("{kind}('',({}),{context})", row(items)));
        let product = self.add(format!("PRODUCT('{name}','{name}','',())"));
        let version = self.add(format!("PRODUCT_DEFINITION_FORMATION('','',{product})"));
        let definition = self.add(format!("PRODUCT_DEFINITION('design','',{version},$)"));
        let about = self.add(format!("PRODUCT_DEFINITION_SHAPE('','',{definition})"));
        self.add(format!("SHAPE_DEFINITION_REPRESENTATION({about},{shapes})"));
        Part { definition, shapes }
    }

    /// Says that a link between two lists places a part in a whole
    pub fn used(&mut self, name: &str, whole: Part, part: Part, link: impl Fn(&mut Self) -> Link) {
        let used = self.add(format!(
            "NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','{name}','',{},{},$)",
            whole.definition, part.definition
        ));
        let about = self.add(format!("PRODUCT_DEFINITION_SHAPE('','',{used})"));
        let link = link(self);
        self.add(format!(
            "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION({link},{about})"
        ));
    }

    /// Moves the frame `from` of the first list onto the frame `to` of the second
    pub fn placed(&mut self, lists: [Link; 2], from: Link, to: Link) -> Link {
        let way = self.add(format!("ITEM_DEFINED_TRANSFORMATION('','',{from},{to})"));
        self.add(format!(
            "(REPRESENTATION_RELATIONSHIP('','',{})\
             REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION({way})\
             SHAPE_REPRESENTATION_RELATIONSHIP())",
            row(&lists)
        ))
    }

    /// The whole file
    pub fn text(&self) -> String {
        let mut out = String::from(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\n\
             DATA;\n",
        );
        for (i, record) in self.records.iter().enumerate() {
            writeln!(out, "#{}={record};", i + 1).unwrap();
        }
        out + "ENDSEC;\nEND-ISO-10303-21;\n"
    }

    pub fn try_read(&self) -> Result<StepModel, ImportError> {
        read(&self.text())
    }

    #[track_caller]
    pub fn read(&self) -> StepModel {
        self.try_read().unwrap()
    }
}

pub fn read(text: &str) -> Result<StepModel, ImportError> {
    read_step(text.as_bytes(), Tolerance::new(0.001, 2.0).unwrap())
}

/// The text with something else in one place, which has to be there
#[track_caller]
pub fn changed(text: &str, old: &str, new: &str) -> String {
    assert!(text.contains(old), "the sample has {old}");
    text.replace(old, new)
}

/// One bar in a file with this unit of length
pub fn one_bar(length: &str) -> Sample {
    let mut s = Sample::default();
    let b = s.bar("bar", 1.0, 2.0);
    let c = s.context_in(length);
    s.part("Bar", &[b], c);
    s
}

/// An assembly of two bars, one at x = 10 and one on its side. `turned` writes the relation from the
/// assembly to the part
pub fn two_bars(turned: bool) -> Sample {
    let mut s = Sample::default();
    let b = s.bar("bar", 1.0, 2.0);
    let c = s.context();
    let part = s.part("Bar", &[b], c);
    let home = s.frame([0.0; 3]);
    let there = [
        s.frame([10.0, 0.0, 0.0]),
        s.turned_frame([0.0, 20.0, 0.0], "1.,0.,0.", "0.,1.,0."),
    ];
    let items = [home, there[0], there[1]];
    let whole = s.part_as("SHAPE_REPRESENTATION", "Pair", &items, c);
    for (i, there) in there.into_iter().enumerate() {
        s.used(&format!("bar {i}"), whole, part, |s| {
            if turned {
                s.placed([whole.shapes, part.shapes], there, home)
            } else {
                s.placed([part.shapes, whole.shapes], home, there)
            }
        });
    }
    s
}
