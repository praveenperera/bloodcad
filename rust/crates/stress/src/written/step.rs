//! STEP files the way CAD programs write them, with exact surfaces, assemblies and units

mod body;
mod curves;
mod judge;
mod profile;
mod records;

use bloodcad_kernel::{Affine, Color, v3};

use super::Contents;
use super::damage::Damage;
use crate::dice::Dice;
use body::Shape;
use curves::Pen;
use records::{Link, Records, Units, real, row};

pub(super) use judge::judged;

/// A body as the file has it
#[derive(Clone, Debug, PartialEq)]
pub struct WrittenBody {
    name: String,
    shape: Shape,
    /// Where the assembly puts it
    places: Vec<Affine>,
    color: Option<Color>,
}

/// Records and parts of them that a reader may trip over
const PIECES: [&str; 22] = [
    "#1",
    "#7=#8;",
    "*",
    "$",
    "(",
    ")",
    ",",
    ";",
    "'",
    "/*",
    "*/",
    ".T.",
    ".F.",
    "ENDSEC;",
    "PLANE",
    "CIRCLE('',#3,1.)",
    "CLOSED_SHELL('',(#1,#2))",
    "((((((((",
    "#5=MAPPED_ITEM('',#5,#5);",
    "SI_UNIT(.MILLI.,.METRE.)",
    "\\X2\\00E4\\X0\\",
    "1.E308",
];

/// A part or a group as the assembly names it
struct Thing {
    name: String,
    definition: Link,
    list: Link,
    /// The frame that its places count from, in its own numbers
    home: Affine,
    home_frame: Link,
    /// Its bodies by number, each with a place in it
    bodies: Vec<(usize, Affine)>,
    is_used: bool,
}

/// How a part gets its place
#[derive(Clone, Copy, PartialEq)]
enum Placing {
    /// A link from the part to the whole, or the other way round
    Linked { turned: bool },
    /// An item in the list of the whole
    Mapped,
}

struct File {
    records: Records,
    bodies: Vec<WrittenBody>,
    things: Vec<Thing>,
}

impl File {
    /// A product with a list of shapes
    fn thing(&mut self, name: String, kind: &str, items: &[Link], units: Units) -> (Link, Link) {
        let r = &mut self.records;
        let (items, context) = (row(items), units.context);
        let list = r.add(format!("{kind}('',{items},{context})"));
        let product = r.add(format!("PRODUCT('{name}','{name}','',())"));
        let version = r.add(format!("PRODUCT_DEFINITION_FORMATION('','',{product})"));
        let definition = r.add(format!("PRODUCT_DEFINITION('design','',{version},$)"));
        let about = r.add(format!("PRODUCT_DEFINITION_SHAPE('','',{definition})"));
        r.add(format!("SHAPE_DEFINITION_REPRESENTATION({about},{list})"));
        (definition, list)
    }

    fn part(&mut self, d: &mut Dice) {
        let units = self.records.some_units(d);
        let number = self.things.len() + 1;
        let name = format!("part {number}");
        let count = 1 + usize::from(d.one_in(4));
        let home = some_home(d);
        let home_frame = self.records.frame_of(units, home);
        let mut items = vec![home_frame];
        let mut bodies = Vec::new();
        for i in 1..=count {
            let shape = Shape::some(d);
            let own = if d.one_in(3) {
                ["lid", "case"][i - 1]
            } else {
                ""
            };
            let mut pen = Pen {
                records: &mut self.records,
                dice: d,
                units,
                place: shape.drawn,
            };
            let item = pen.body(&shape, own);
            items.push(item);
            let color = d.one_in(3).then(|| self.color(d, item));
            bodies.push((self.bodies.len(), Affine::IDENTITY));
            self.bodies.push(WrittenBody {
                name: match (count, own) {
                    (1, _) => name.clone(),
                    (_, "") => format!("{name} {i}"),
                    (_, own) => format!("{name}/{own}"),
                },
                shape,
                places: Vec::new(),
                color,
            });
        }
        let kind = "ADVANCED_BREP_SHAPE_REPRESENTATION";
        let (definition, list) = self.thing(name.clone(), kind, &items, units);
        self.things.push(Thing {
            name,
            definition,
            list,
            home,
            home_frame,
            bodies,
            is_used: false,
        });
    }

    fn color(&mut self, d: &mut Dice, item: Link) -> Color {
        let mut share = || [0, 51, 102, 153, 204, 255][d.row(6)];
        let color = Color {
            red: share(),
            green: share(),
            blue: share(),
        };
        let Color { red, green, blue } = color;
        let shares = [red, green, blue].map(|s| real(f64::from(s) / 255.0));
        let r = &mut self.records;
        let made = r.add(format!("COLOUR_RGB('',{})", shares.join(",")));
        let area = r.add(format!("FILL_AREA_STYLE_COLOUR('',{made})"));
        let area = r.add(format!("FILL_AREA_STYLE('',({area}))"));
        let area = r.add(format!("SURFACE_STYLE_FILL_AREA({area})"));
        let side = r.add(format!("SURFACE_SIDE_STYLE('',({area}))"));
        let used = r.add(format!("SURFACE_STYLE_USAGE(.BOTH.,{side})"));
        let style = r.add(format!("PRESENTATION_STYLE_ASSIGNMENT(({used}))"));
        r.add(format!("STYLED_ITEM('',({style}),{item})"));
        color
    }

    /// Puts one to three of the things before it into a group
    fn group(&mut self, d: &mut Dice) {
        let units = self.records.some_units(d);
        let name = format!("group {}", self.things.len() + 1);
        let home = some_home(d);
        let home_frame = self.records.frame_of(units, home);
        let mut items = vec![home_frame];
        let mut bodies = Vec::new();
        let mut links = Vec::new();
        for _ in 0..=d.row(3) {
            let member = d.row(self.things.len());
            let place = if d.one_in(6) {
                Affine::IDENTITY
            } else {
                d.place(100.0)
            };
            let thing = &mut self.things[member];
            thing.is_used = true;
            let inside = thing.bodies.iter();
            bodies.extend(inside.map(|&(body, own)| (body, own.then(place))));
            let there = self.records.frame_of(units, thing.home.then(place));
            let how = match d.pick(3) {
                0 => Placing::Mapped,
                n => Placing::Linked { turned: n == 1 },
            };
            if how == Placing::Mapped {
                let (from, list) = (thing.home_frame, thing.list);
                let map = self
                    .records
                    .add(format!("REPRESENTATION_MAP({from},{list})"));
                items.push(self.records.add(format!("MAPPED_ITEM('',{map},{there})")));
            } else {
                items.push(there);
                links.push((member, there, how));
            }
        }
        let kind = "SHAPE_REPRESENTATION";
        let (definition, list) = self.thing(name.clone(), kind, &items, units);
        for (member, there, how) in links {
            let thing = &self.things[member];
            let part = thing.definition;
            let mut ends = [(thing.list, thing.home_frame), (list, there)];
            if how == (Placing::Linked { turned: true }) {
                ends.reverse();
            }
            let [(first, from), (last, to)] = ends;
            let label = &thing.name;
            let r = &mut self.records;
            let used = r.add(format!(
                "NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','{label}','',{definition},{part},$)"
            ));
            let about = r.add(format!("PRODUCT_DEFINITION_SHAPE('','',{used})"));
            let way = r.add(format!("ITEM_DEFINED_TRANSFORMATION('','',{from},{to})"));
            let link = r.add(format!(
                "(REPRESENTATION_RELATIONSHIP('','',{first},{last})\
                 REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION({way})\
                 SHAPE_REPRESENTATION_RELATIONSHIP())"
            ));
            r.add(format!(
                "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION({link},{about})"
            ));
        }
        self.things.push(Thing {
            name,
            definition,
            list,
            home,
            home_frame,
            bodies,
            is_used: false,
        });
    }
}

/// The frame of a part that its places count from, which is mostly the origin
fn some_home(d: &mut Dice) -> Affine {
    if d.one_in(3) {
        d.turn().then(Affine::shift(v3(5.0, -3.0, 2.0)))
    } else {
        Affine::IDENTITY
    }
}

pub(super) fn step(d: &mut Dice, damage: &mut Damage) -> (Vec<u8>, Contents) {
    let mut file = File {
        records: Records::default(),
        bodies: Vec::new(),
        things: Vec::new(),
    };
    for _ in 0..=d.row(2) {
        file.part(d);
    }
    for _ in 0..d.row(4) {
        file.group(d);
    }
    // whatever no group uses stays where it is
    for thing in file.things.iter().filter(|t| !t.is_used) {
        for &(body, place) in &thing.bodies {
            file.bodies[body].places.push(place);
        }
    }
    let text = file.records.text(d);
    let text = damage.text(text, &PIECES);
    (text.into_bytes(), Contents::Bodies(file.bodies))
}
