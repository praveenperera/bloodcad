//! Bodies that turn or pull an outline, with all their faces and edges

use std::f64::consts::PI;

use feruscad_kernel::trig::sin_cos;
use feruscad_kernel::{Affine, V2, V3, v2, v3};

use super::curves::{Pen, Way, space_of};
use super::profile::{self, Piece};
use super::records::{Link, UP, flag, row};
use crate::dice::Dice;

/// What a body looks like where it is drawn, in numbers
#[derive(Clone, Debug, PartialEq)]
pub(in crate::written) enum Form {
    /// Outlines that go up by a height
    Pulled {
        /// The first one is outside, and the material lies on the left of all
        outlines: Vec<Vec<Piece>>,
        height: f64,
    },
    /// An outline around the third axis, with its x across and its y along the axis
    Turned(Vec<Piece>),
}

/// A body with a hollow, maybe, where it is drawn
#[derive(Clone, Debug, PartialEq)]
pub(in crate::written) struct Shape {
    pub(super) form: Form,
    /// The radius of a ball in it, and where that is
    pub(super) hollow: Option<(f64, V3)>,
    /// Where it is drawn
    pub(super) drawn: Affine,
}

impl Form {
    fn some(d: &mut Dice) -> Self {
        if d.one_in(3) {
            Self::Pulled {
                outlines: profile::to_pull(d),
                height: d.between(1.0, 30.0),
            }
        } else {
            Self::Turned(profile::to_turn(d))
        }
    }

    pub(super) fn volume(&self) -> f64 {
        match self {
            Self::Pulled { outlines, height } => {
                height * outlines.iter().map(|o| profile::area(o)).sum::<f64>()
            }
            Self::Turned(outline) => profile::turned_volume(outline),
        }
    }

    /// How far a point is from the surface. Only close to it the number is right
    fn distance(&self, p: V3) -> f64 {
        match self {
            Self::Turned(outline) => {
                let p = v2(v2(p.x, p.y).len(), p.z);
                profile::distance(outline, p)
            }
            Self::Pulled { outlines, height } => {
                let gaps = outlines.iter().map(|o| profile::distance(o, v2(p.x, p.y)));
                let wall = gaps.fold(f64::INFINITY, f64::min);
                let past = (-p.z).max(p.z - height);
                if past > 0.0 { past } else { wall.min(-past) }
            }
        }
    }

    /// A ball that has material all around, or nothing where the middle is no safe place
    fn hollow(&self, d: &mut Dice) -> Option<(f64, V3)> {
        let at = match self {
            Self::Pulled { outlines, height } if outlines.len() == 1 => v3(0.0, 0.0, height / 2.0),
            Self::Turned(outline) if outline[0].from.x == 0.0 => {
                let (low, high) = (outline[0].from.y, outline[outline.len() - 1].to.y);
                v3(0.0, 0.0, (low + high) / 2.0)
            }
            _ => return None,
        };
        Some((self.distance(at) * d.between(0.2, 0.8), at))
    }
}

impl Shape {
    pub(super) fn some(d: &mut Dice) -> Self {
        let form = Form::some(d);
        let hollow = if d.one_in(4) { form.hollow(d) } else { None };
        let drawn = if d.one_in(3) {
            Affine::IDENTITY
        } else {
            d.place(50.0)
        };
        Self {
            form,
            hollow,
            drawn,
        }
    }

    pub(super) fn volume(&self) -> f64 {
        let ball = self.hollow.map_or(0.0, |(r, _)| 4.0 / 3.0 * PI * r * r * r);
        self.form.volume() - ball
    }

    /// How far a point is from the surface, in the frame of the drawing. Only close to it the
    /// number is right
    pub(super) fn distance(&self, p: V3) -> f64 {
        let outside = self.form.distance(p);
        self.hollow.map_or(outside, |(r, at)| {
            outside.min((p.distance_to(at) - r).abs())
        })
    }
}

/// An edge with the way that an outline takes along it
#[derive(Clone, Copy)]
struct Used {
    edge: Link,
    forward: bool,
}

impl Used {
    fn turned(self) -> Self {
        Self {
            forward: !self.forward,
            ..self
        }
    }
}

fn turned(outline: &[Used]) -> Vec<Used> {
    outline.iter().rev().map(|u| u.turned()).collect()
}

impl Pen<'_> {
    fn corner(&mut self, at: V3) -> Link {
        let p = self.point(at);
        self.records.add(format!("VERTEX_POINT('',{p})"))
    }

    fn edge(&mut self, from: Link, to: Link, way: Way) -> Used {
        let (curve, sense) = self.curve(way);
        // the same edge can start at either end
        let forward = self.dice.one_in(2);
        let (first, last) = if forward { (from, to) } else { (to, from) };
        let sense = flag(sense == forward);
        let edge = self
            .records
            .add(format!("EDGE_CURVE('',{first},{last},{curve},{sense})"));
        Used { edge, forward }
    }

    /// Outlines go counterclockwise, seen from the outside of the body
    fn face(&mut self, (surface, sense): (Link, bool), outlines: &[Vec<Used>]) -> Link {
        let mut bounds = Vec::new();
        for (i, outline) in outlines.iter().filter(|o| !o.is_empty()).enumerate() {
            let forward = !self.dice.one_in(4);
            let outline = if forward {
                outline.clone()
            } else {
                turned(outline)
            };
            let used: Vec<Link> = outline
                .iter()
                .map(|u| {
                    let (edge, sense) = (u.edge, flag(u.forward));
                    self.records
                        .add(format!("ORIENTED_EDGE('',*,*,{edge},{sense})"))
                })
                .collect();
            let ring = self.records.add(format!("EDGE_LOOP('',{})", row(used)));
            let word = ["FACE_OUTER_BOUND", "FACE_BOUND"][i.min(1)];
            let sense = flag(forward);
            bounds.push(self.records.add(format!("{word}('',{ring},{sense})")));
        }
        let (bounds, sense) = (row(bounds), flag(sense));
        self.records
            .add(format!("ADVANCED_FACE('',{bounds},{surface},{sense})"))
    }

    fn turned_faces(&mut self, outline: &[Piece]) -> Vec<Link> {
        // a face goes all the way around with a seam, or there are two halves
        let parts = 1 + self.dice.row(2);
        let step = 2.0 * PI / parts as f64;
        let ways: Vec<V3> = (0..parts)
            .map(|k| {
                let (sin, cos) = sin_cos(step * k as f64);
                v3(cos, sin, 0.0)
            })
            .collect();
        let to_space = |p: V2, x: V3| x * p.x + UP * p.y;
        // the corners of each place on the outline, which share one on the axis
        let mut corners = Vec::new();
        let ends = outline.iter().map(|p| p.from);
        let is_open = outline[0].from.x == 0.0;
        let last = is_open.then(|| outline[outline.len() - 1].to);
        let places: Vec<V2> = ends.chain(last).collect();
        for &p in &places {
            let row = if p.x == 0.0 {
                let tip = self.corner(to_space(p, ways[0]));
                vec![tip; parts]
            } else {
                ways.iter().map(|&x| self.corner(to_space(p, x))).collect()
            };
            corners.push(row);
        }
        let mut rings = Vec::new();
        for (p, corners) in places.iter().zip(&corners) {
            let ring: Vec<Used> = (0..if p.x == 0.0 { 0 } else { parts })
                .map(|k| {
                    let way = Way::Arc {
                        center: UP * p.y,
                        x: v3(1.0, 0.0, 0.0),
                        y: v3(0.0, 1.0, 0.0),
                        radius: p.x,
                        start: step * k as f64,
                        sweep: step,
                    };
                    self.edge(corners[k], corners[(k + 1) % parts], way)
                })
                .collect();
            rings.push(ring);
        }
        let mut faces = Vec::new();
        for (i, &piece) in outline.iter().enumerate() {
            let next = (i + 1) % places.len();
            let is_flat = piece.from.y == piece.to.y;
            // a disk or a flat ring needs no seam, and some programs write none on round faces too
            let is_ring = piece.from.x > 0.0 && piece.to.x > 0.0;
            let whole = parts == 1 && (is_flat || is_ring && self.dice.one_in(3));
            let sides: Vec<Used> = (0..if whole { 0 } else { parts })
                .map(|k| {
                    let x = ways[k];
                    let way = space_of(piece, |p| to_space(p, x), x, UP);
                    self.edge(corners[i][k], corners[next][k], way)
                })
                .collect();
            for k in 0..parts {
                let surface = self.turned_surface(piece);
                let low = rings[i].get(k).copied();
                let high = rings[next].get(k).map(|u| u.turned());
                let bounds = if whole {
                    let ends = [low, high].map(|ring| ring.into_iter().collect());
                    let [low, high] = ends;
                    // the outer one comes first
                    if piece.from.x > piece.to.x {
                        vec![low, high]
                    } else {
                        vec![high, low]
                    }
                } else {
                    let up = sides[(k + 1) % parts];
                    let down = sides[k].turned();
                    let around = low.into_iter().chain([up]).chain(high).chain([down]);
                    vec![around.collect()]
                };
                faces.push(self.face(surface, &bounds));
            }
        }
        faces
    }

    fn pulled_faces(&mut self, outlines: &[Vec<Piece>], height: f64) -> Vec<Link> {
        let at = |p: V2, z: f64| v3(p.x, p.y, z);
        let across = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)];
        let mut faces = Vec::new();
        let mut ends = [Vec::new(), Vec::new()];
        for outline in outlines {
            let mut rings = Vec::new();
            let mut corners = Vec::new();
            for z in [0.0, height] {
                let row: Vec<Link> = outline.iter().map(|p| self.corner(at(p.from, z))).collect();
                let ring: Vec<Used> = (0..outline.len())
                    .map(|i| {
                        let way = space_of(outline[i], |p| at(p, z), across[0], across[1]);
                        self.edge(row[i], row[(i + 1) % row.len()], way)
                    })
                    .collect();
                rings.push(ring);
                corners.push(row);
            }
            let ups: Vec<Used> = (0..outline.len())
                .map(|i| {
                    let p = outline[i].from;
                    let way = Way::Line(at(p, 0.0), at(p, height));
                    self.edge(corners[0][i], corners[1][i], way)
                })
                .collect();
            for (i, &piece) in outline.iter().enumerate() {
                let surface = self.pulled_surface(piece, height);
                let next = ups[(i + 1) % ups.len()];
                let around = vec![rings[0][i], next, rings[1][i].turned(), ups[i].turned()];
                faces.push(self.face(surface, &[around]));
            }
            ends[0].push(turned(&rings[0]));
            ends[1].push(rings.swap_remove(1));
        }
        let reach = profile::reach(&outlines[0]);
        for (outlines, (z, normal)) in ends.iter().zip([(0.0, UP * -1.0), (height, UP)]) {
            let surface = self.plane(UP * z, normal, across[0], reach);
            faces.push(self.face(surface, outlines));
        }
        faces
    }

    fn shell(&mut self, faces: &[Link]) -> Link {
        self.records.add(format!("CLOSED_SHELL('',{})", row(faces)))
    }

    /// The record of a body
    pub(super) fn body(&mut self, shape: &Shape, name: &str) -> Link {
        let faces = match &shape.form {
            Form::Turned(outline) => self.turned_faces(outline),
            Form::Pulled { outlines, height } => self.pulled_faces(outlines, *height),
        };
        let outside = self.shell(&faces);
        let Some((radius, at)) = shape.hollow else {
            return self
                .records
                .add(format!("MANIFOLD_SOLID_BREP('{name}',{outside})"));
        };
        let side = profile::Side::Arc {
            center: v2(0.0, at.z),
            is_left: true,
        };
        let ball = Piece {
            from: v2(0.0, at.z - radius),
            to: v2(0.0, at.z + radius),
            side,
        };
        let faces = self.turned_faces(&[ball]);
        let inside = self.shell(&faces);
        // the ball is written as a body, so its surface has to be turned to face the hollow
        let inside = self
            .records
            .add(format!("ORIENTED_CLOSED_SHELL('',*,{inside},.F.)"));
        self.records
            .add(format!("BREP_WITH_VOIDS('{name}',{outside},({inside}))"))
    }
}
