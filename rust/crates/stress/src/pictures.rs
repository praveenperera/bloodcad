//! Pictures of random pairs of solids, from random sides, cut, close by or broken

mod judge;

use feruscad_kernel::{Id, ShapeError, Solid, V3, v3};
use feruscad_view::{Bed, Cut, Look, Mesh, MeshError, NARROWEST, Part, Sheet, SheetError, View};

use crate::cases::{Case, Family};
use crate::dice::Dice;

pub use judge::{PictureVerdict, picture_judge};

/// A family of pictures
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pictured {
    /// Two solids that often share space, with all views or the brief ones
    Whole,
    /// Two views, some with overhangs, a bed or a solid to see through
    Sides,
    /// A cut along a random plane, seen straight and from a corner
    Cut,
    /// A small place with a marked face and points
    Close,
    /// A solid with triangles that are missing or turned
    Broken,
}

/// Why a seed has no picture
#[derive(Clone, Copy, Debug)]
pub enum NoPicture {
    /// The kernel makes no solid from these numbers
    Shape(ShapeError),
    /// The solid cannot be drawn
    Mesh(MeshError),
    /// The views cannot be drawn
    Sheet(SheetError),
}

impl From<ShapeError> for NoPicture {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<MeshError> for NoPicture {
    fn from(e: MeshError) -> Self {
        Self::Mesh(e)
    }
}

impl From<SheetError> for NoPicture {
    fn from(e: SheetError) -> Self {
        Self::Sheet(e)
    }
}

const SIDES: [View; 8] = [
    View::Front,
    View::Back,
    View::Left,
    View::Right,
    View::Top,
    View::Bottom,
    View::Corner,
    View::Under,
];

fn side(d: &mut Dice) -> View {
    SIDES[d.row(SIDES.len())]
}

impl Pictured {
    /// All of them
    pub const ALL: [Self; 5] = [
        Self::Whole,
        Self::Sides,
        Self::Cut,
        Self::Close,
        Self::Broken,
    ];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Whole => "whole",
            Self::Sides => "sides",
            Self::Cut => "cut",
            Self::Close => "close",
            Self::Broken => "broken",
        }
    }

    /// The solids of a seed, and the numbers that choose how to draw them
    fn chosen(self, seed: u64) -> Result<(Case, Dice), NoPicture> {
        // numbers of their own, as the solids use up those of the seed
        let mut d = Dice::new(seed + (1 << 32));
        let case = Case::build(Family::ALL[d.row(Family::ALL.len())], seed)?;
        Ok((case, d))
    }

    /// The solids that the sheet of a seed shows
    pub fn pair(self, seed: u64) -> Result<Case, NoPicture> {
        Ok(self.chosen(seed)?.0)
    }

    /// The sheet of a seed
    pub fn sheet(self, seed: u64) -> Result<Sheet, NoPicture> {
        let (Case { p, q }, mut d) = self.chosen(seed)?;
        let width = NARROWEST + d.row(200);
        let sheet = |parts| Sheet::new(self.name(), parts).with_width(width);
        if self == Self::Broken {
            let part = broken(&p, &mut d)?;
            let views = vec![side(&mut d), side(&mut d)];
            return Ok(sheet(vec![part]).with_views(views));
        }
        let mut first = Part::new("first", Mesh::of_solid(&p)?)?;
        let mut second = Part::new("second", Mesh::of_solid(&q)?)?;
        let bounds = p.bounds();
        Ok(match self {
            Self::Whole => {
                let sheet = sheet(vec![first, second]);
                if d.one_in(2) { sheet.brief() } else { sheet }
            }
            Self::Sides => {
                if d.one_in(3) {
                    second = second.with_look(Look::SeeThrough);
                }
                if d.one_in(3) {
                    first = first.with_overhangs(d.between(0.0, 90.0))?;
                }
                let bed = if d.one_in(3) {
                    let wide = d.between(50.0, 250.0);
                    Some(Bed::new(wide, d.between(50.0, 250.0))?)
                } else {
                    None
                };
                let views = vec![side(&mut d), side(&mut d)];
                let sheet = sheet(vec![first, second]).with_views(views);
                match bed {
                    Some(bed) => sheet.on_bed(bed),
                    None => sheet,
                }
            }
            Self::Cut => {
                let at = bounds.low + bounds.size() * d.between(0.0, 1.0);
                let mut cut = match d.pick(4) {
                    0 => Cut::x(at.x),
                    1 => Cut::y(at.y),
                    2 => Cut::z(at.z),
                    _ => Cut::plane(at, d.shift(1.0))?,
                };
                if d.one_in(2) {
                    cut = cut.flipped();
                }
                if d.one_in(4) {
                    second = second.with_look(Look::SeeThrough);
                }
                sheet(vec![first, second]).with_views(vec![View::Cut(cut), View::Opened(cut)])
            }
            Self::Close | Self::Broken => {
                // a corner belongs to several faces, the middle of a triangle to one
                let row = d.row(p.corners().len() / 3);
                let corner = |k: usize| p.points()[p.corners().as_slice()[3 * row + k]];
                let near = (corner(0) + corner(1) + corner(2)) * (1.0 / 3.0);
                let wide = bounds.size().len() * d.between(0.01, 0.5);
                let beside = near + d.shift(1.0);
                sheet(vec![first.with_face(near), second])
                    .with_views(vec![side(&mut d), View::Corner])
                    .with_point(near)
                    .with_note(beside, "one", "a note")
                    .zoomed(near, wide)
            }
        })
    }
}

/// The solid with up to three triangles gone or turned around
fn broken(s: &Solid, d: &mut Dice) -> Result<Part, MeshError> {
    let corners = s.corners().iter().map(|c| c.row() as u32);
    let corners: Vec<u32> = corners.collect();
    let mut triangles: Vec<[u32; 3]> = corners.as_chunks().0.to_vec();
    for _ in 0..1 + d.pick(3) {
        let k = d.row(triangles.len());
        if d.one_in(2) {
            triangles.swap_remove(k);
        } else {
            triangles[k].swap(0, 1);
        }
    }
    let points: Vec<V3> = s.points().iter().map(|p| v3(p.x, p.y, p.z)).collect();
    Ok(Part::flawed("first", Mesh::new(&points, &triangles)?))
}
