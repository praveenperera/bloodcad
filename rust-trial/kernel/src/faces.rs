//! `cad/faces.blood` and `cad/faces_names.blood`, only what a Boolean does with faces

use crate::surface::Surface;
use std::collections::HashSet;

/// The number of a model face
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FaceNumber {
    pub index: usize,
}

/// Which faces of a feature a name stands for
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FacePart {
    All,
    Start,
    End,
    Side { n: u64, of: u64 },
}

/// Where the face behind a name is now
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum NamePlace {
    Whole(FaceNumber),
    Within { face: FaceNumber, area: f64, group: FaceNumber },
    Unsure(FaceNumber),
    Gone,
}

/// One face with a name
#[derive(Clone, PartialEq, Debug)]
pub struct NameRow {
    pub feature: String,
    pub part: FacePart,
    pub place: NamePlace,
}

/// The model faces of a solid: the number of the face for each triangle, and the surface for each number
#[derive(Clone, PartialEq, Debug)]
pub struct Faces {
    pub of: Vec<FaceNumber>,
    pub surfaces: Vec<Surface>,
    pub names: Vec<NameRow>,
    pub sides: Option<u64>,
}

impl FaceNumber {
    fn later(self, by: usize) -> FaceNumber {
        FaceNumber { index: by + self.index }
    }
}

impl NamePlace {
    fn behind(self, by: usize) -> NamePlace {
        match self {
            NamePlace::Whole(n) => NamePlace::Whole(n.later(by)),
            NamePlace::Within { face, area, group } => {
                NamePlace::Within { face: face.later(by), area, group: group.later(by) }
            }
            NamePlace::Unsure(n) => NamePlace::Unsure(n.later(by)),
            NamePlace::Gone => NamePlace::Gone,
        }
    }
}

impl NameRow {
    fn number(&self) -> Option<FaceNumber> {
        match self.place {
            NamePlace::Whole(n) | NamePlace::Unsure(n) => Some(n),
            NamePlace::Within { face, .. } => Some(face),
            NamePlace::Gone => None,
        }
    }

    fn at(&self, place: NamePlace) -> NameRow {
        NameRow { feature: self.feature.clone(), part: self.part, place }
    }

    fn key(&self) -> String {
        let part = match self.part {
            FacePart::All => "a".to_string(),
            FacePart::Start => "s".to_string(),
            FacePart::End => "e".to_string(),
            FacePart::Side { n, of } => format!("{n}/{of}"),
        };
        format!("{part} {}", self.feature)
    }
}

impl Faces {
    /// The faces of two solids as one list, where `of` holds the new number of each triangle
    pub fn followed_by(&self, next: &Faces, of: Vec<FaceNumber>) -> Faces {
        let mut surfaces = self.surfaces.clone();
        for &s in &next.surfaces {
            surfaces.push(s);
        }
        let mut names = self.names.clone();
        names.append(&mut next.names_behind(self.surfaces.len()));
        Faces { of, surfaces, names, sides: None }
    }

    fn names_behind(&self, by: usize) -> Vec<NameRow> {
        self.names.iter().map(|r| r.at(r.place.behind(by))).collect()
    }

    /// The same faces after an edit gave them other triangles
    pub fn with_triangles(&self, of: Vec<FaceNumber>) -> Faces {
        let names = if self.names.is_empty() {
            vec![]
        } else {
            rows_in_use(&self.names, &numbers_in_use(&of, self.surfaces.len()))
        };
        Faces { of, surfaces: self.surfaces.clone(), names, sides: None }
    }
}

fn numbers_in_use(of: &[FaceNumber], count: usize) -> Vec<bool> {
    let mut used = vec![false; count];
    for f in of {
        used[f.index] = true;
    }
    used
}

fn rows_in_use(rows: &[NameRow], used: &[bool]) -> Vec<NameRow> {
    let mut gone = HashSet::new();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        if r.number().is_some_and(|n| used[n.index]) {
            out.push(r.clone());
        } else if gone.insert(r.key()) {
            out.push(r.at(NamePlace::Gone));
        }
    }
    out
}
