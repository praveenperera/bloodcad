//! Shapes with known answers, from files that both languages read

use crate::bend::{Case, Push};
use crate::lines::{Skin, V3};
use crate::printed::{Print, Up};
use crate::touch::Spot;
use std::fmt::{Display, Formatter};

/// A shape whose answer is known, for 1 N and plastic of stiffness 1
#[derive(Debug)]
pub struct Known {
    pub name: String,
    pub skin: Skin,
    pub case: Case,
    /// The thickness that has to be well resolved
    pub wall: f64,
    /// The largest strain, where a formula tells it
    pub strain: Option<f64>,
    pub gives: f64,
}

/// A line of a file that says nothing, by its number from 1, or 0 for the file as a whole
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable(pub usize);

impl Display for Unreadable {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {} of the case cannot be read", self.0)
    }
}
impl std::error::Error for Unreadable {}

impl Known {
    pub fn parse(text: &str) -> Result<Known, Unreadable> {
        let mut name = None;
        let (mut wall, mut gives, mut strain, mut up) = (None, None, None, None);
        let (mut walls, mut filled) = (None, None);
        let mut corners: Vec<V3> = Vec::new();
        let (mut holds, mut against, mut pushes) = (Vec::new(), Vec::new(), Vec::new());
        for (i, line) in text.lines().enumerate() {
            let bad = Unreadable(i + 1);
            let (word, rest) = line.split_once(' ').ok_or(bad)?;
            match word {
                "name" => {
                    name = Some(rest.to_owned());
                    continue;
                }
                "walls" => {
                    walls = Some(rest.parse().map_err(|_| bad)?);
                    continue;
                }
                _ => {}
            }
            let (kind, rest) = match word {
                "hold" | "against" | "push" => rest.split_once(' ').ok_or(bad)?,
                _ => ("", rest),
            };
            let n: Vec<f64> = rest.split(' ').map(str::parse).collect::<Result<_, _>>().map_err(|_| bad)?;
            match (word, kind, n[..].as_ref()) {
                ("wall", _, &[x]) => wall = Some(x),
                ("gives", _, &[x]) => gives = Some(x),
                ("strain", _, &[x]) => strain = Some(x),
                ("filled", _, &[x]) => filled = Some(x),
                ("up", _, &[x, y, z]) => up = Some([x, y, z]),
                ("corner", _, &[x, y, z]) => corners.push([x, y, z]),
                ("hold", _, n) => holds.push(spot(kind, n).ok_or(bad)?),
                ("against", _, n) => against.push(spot(kind, n).ok_or(bad)?),
                ("push", _, &[ref n @ .., x, y, z]) => {
                    pushes.push(Push { spot: spot(kind, n).ok_or(bad)?, way: [x, y, z] });
                }
                _ => return Err(bad),
            }
        }
        let missing = Unreadable(0);
        let print = Print { up: Up::Along(up.ok_or(missing)?), walls, filled };
        Ok(Known {
            name: name.ok_or(missing)?,
            skin: Skin::new(corners).ok_or(missing)?,
            case: Case { holds, against, pushes, print },
            wall: wall.ok_or(missing)?,
            strain,
            gives: gives.ok_or(missing)?,
        })
    }
}

fn spot(kind: &str, n: &[f64]) -> Option<Spot> {
    match (kind, n) {
        ("face", &[x, y, z]) => Some(Spot::Face([x, y, z])),
        ("around", &[x, y, z, wide]) => Some(Spot::Around { at: [x, y, z], wide }),
        _ => None,
    }
}
