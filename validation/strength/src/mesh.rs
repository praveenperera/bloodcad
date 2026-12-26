//! What gmsh gets and what it gives back

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

use crate::Trouble;
use crate::patch::{Facets, Lines};
use crate::point::{Point, point};
use crate::surface::edge_of;
use crate::words::{of_point, short};

/// How large the pieces of a mesh are, in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grain {
    /// Far from sharp lines
    pub coarse: f64,
    /// At them
    pub fine: f64,
}

impl Grain {
    /// Both sizes `k` times
    pub fn times(self, k: f64) -> Self {
        Self {
            coarse: self.coarse * k,
            fine: self.fine * k,
        }
    }
}

/// The number of all faces that nothing holds or loads
const FREE: usize = 900;

/// A body that is cut into pieces
pub struct Mesh {
    /// The places of the points
    pub points: Vec<Point>,
    /// Ten points each: four corners, then the middles of the edges 12, 23, 31, 14, 24, 34, as CalculiX counts them
    pub bricks: Vec<[usize; 10]>,
    /// Six points for each piece of the surface, with the number of the hold or load
    pub skins: Vec<([usize; 6], usize)>,
}

fn listed(ids: impl IntoIterator<Item = usize>) -> String {
    let words: Vec<String> = ids.into_iter().map(|id| (id + 1).to_string()).collect();
    words.join(", ")
}

impl Facets {
    /// The input of gmsh for the body
    pub fn geo(&self, lines: &Lines, grain: Grain) -> Result<String, Trouble> {
        let mut out = String::from(
            "Mesh.MshFileVersion = 2.2;\nMesh.SecondOrderLinear = 1;\nMesh.MeshSizeExtendFromBoundary = 0;\n\
             Mesh.MeshSizeFromPoints = 0;\nGeneral.NumThreads = 2;\n",
        );
        let mut used = HashSet::new();
        for at in lines
            .ends
            .iter()
            .flat_map(|(a, b)| [*a, *b])
            .filter(|at| used.insert(*at))
        {
            let Point { x, y, z } = self.points[at];
            let _ = writeln!(out, "Point({}) = {{{x}, {y}, {z}}};", at + 1);
        }
        for (i, (a, b)) in lines.ends.iter().enumerate() {
            let _ = writeln!(out, "Line({}) = {{{}, {}}};", i + 1, a + 1, b + 1);
        }
        let mut chains = 0;
        for (i, face) in self.faces.iter().enumerate() {
            let mut names = vec![];
            for chain in &face.loops {
                chains += 1;
                let mut words = vec![];
                let mut around = Point::default();
                let start = self.points[chain[0]];
                for k in 0..chain.len() {
                    let (a, b) = (chain[k], chain[(k + 1) % chain.len()]);
                    let id = lines.id[&edge_of(a, b)] + 1;
                    words.push(if a < b {
                        id.to_string()
                    } else {
                        format!("-{id}")
                    });
                    around = around + (self.points[a] - start).cross(self.points[b] - start);
                }
                let _ = writeln!(out, "Curve Loop({chains}) = {{{}}};", words.join(", "));
                names.push((around.dot(face.normal), chains));
            }
            // gmsh wants the outline first, which is the one that runs around the face the right way
            names.sort_by(|a, b| b.0.total_cmp(&a.0));
            if names.len() > 1 && names[1].0 > 0.0 {
                let at = of_point(self.points[face.loops[0][0]]);
                return Err(Trouble::Shape(format!("a face has two outlines at {at}")));
            }
            let list = listed(names.iter().map(|name| name.1 - 1));
            let _ = writeln!(out, "Plane Surface({}) = {{{list}}};", i + 1);
        }
        let shells = self.shells();
        for (i, shell) in shells.iter().enumerate() {
            let list = listed(shell.iter().copied());
            let _ = writeln!(out, "Surface Loop({}) = {{{list}}};", i + 1);
        }
        let all = listed(0..shells.len());
        let _ = writeln!(
            out,
            "Volume(1) = {{{all}}};\nPhysical Volume(1000) = {{1}};"
        );
        let mut labels: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, face) in self.faces.iter().enumerate() {
            // without a number of its own, a face would be missing in the file
            labels
                .entry(face.label.unwrap_or(FREE))
                .or_default()
                .push(i);
        }
        for (label, own) in labels {
            let _ = writeln!(
                out,
                "Physical Surface({}) = {{{}}};",
                label + 1,
                listed(own)
            );
        }
        let sharp: Vec<usize> = (0..lines.sharp.len()).filter(|i| lines.sharp[*i]).collect();
        let bulk = short(grain.coarse);
        if !sharp.is_empty() {
            let (near, far) = (1.5 * grain.fine, 2.5 * (grain.coarse - grain.fine));
            let _ = write!(
                out,
                "Field[1] = Distance;\nField[1].CurvesList = {{{}}};\nField[1].Sampling = 200;\n\
                 Field[2] = Threshold;\nField[2].InField = 1;\nField[2].SizeMin = {};\nField[2].SizeMax = {bulk};\n\
                 Field[2].DistMin = {};\nField[2].DistMax = {};\nBackground Field = 2;\n",
                listed(sharp),
                short(grain.fine),
                short(near),
                short(near + far)
            );
        }
        let _ = writeln!(out, "Mesh.MeshSizeMax = {bulk};");
        Ok(out)
    }
}

/// Reads the numbers of a file one after the other, without a list of words
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    /// Begins at the front of a file
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }
    /// Goes behind the next place of a text, or fails with `why`
    pub fn skip_to(&mut self, mark: &str, why: &str) -> Result<(), Trouble> {
        let found = find(&self.bytes[self.at..], mark.as_bytes());
        self.at += found.ok_or_else(|| Trouble::Tool(why.into()))? + mark.len();
        Ok(())
    }
    /// Goes to the next line
    pub fn line_end(&mut self) {
        let rest = &self.bytes[self.at..];
        self.at += rest
            .iter()
            .position(|b| *b == b'\n')
            .map_or(rest.len(), |i| i + 1);
    }
    /// Whether the next word is a number and not the title of another table
    pub fn has_number(&mut self) -> bool {
        let from = self.at;
        let is_number = self
            .word()
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_digit());
        self.at = from;
        is_number
    }
    /// The next word that blanks or line ends stand around, or nothing at the end
    fn word(&mut self) -> &'a str {
        let rest = &self.bytes[self.at..];
        let from = rest.iter().position(|b| *b > b' ').unwrap_or(rest.len());
        let long = rest[from..]
            .iter()
            .position(|b| *b <= b' ')
            .unwrap_or(rest.len() - from);
        self.at += from + long;
        std::str::from_utf8(&rest[from..from + long]).unwrap_or_default()
    }
    fn parsed<T: std::str::FromStr>(&mut self) -> Result<T, Trouble> {
        let word = self.word();
        let why = || {
            let own = if word.is_empty() { "its end" } else { word };
            format!("a file of gmsh or CalculiX has {own} where a number belongs")
        };
        word.parse().map_err(|_| Trouble::Tool(why()))
    }
    /// A whole number
    pub fn whole(&mut self) -> Result<usize, Trouble> {
        self.parsed()
    }
    /// A finite number
    pub fn real(&mut self) -> Result<f64, Trouble> {
        let x: f64 = self.parsed()?;
        if x.is_finite() {
            Ok(x)
        } else {
            Err(Trouble::Tool("a result is not finite".into()))
        }
    }
    /// Three numbers
    pub fn place(&mut self) -> Result<Point, Trouble> {
        Ok(point(self.real()?, self.real()?, self.real()?))
    }
}

/// Where a text begins in some bytes
fn find(bytes: &[u8], mark: &[u8]) -> Option<usize> {
    let mut from = 0;
    loop {
        let next = from + bytes[from..].iter().position(|b| *b == mark[0])?;
        if bytes[next..].starts_with(mark) {
            return Some(next);
        }
        from = next + 1;
    }
}

impl Mesh {
    /// Reads the mesh that gmsh wrote in its format 2.2
    pub fn read(bytes: &[u8]) -> Result<Self, Trouble> {
        let mut r = Reader::new(bytes);
        r.skip_to("$Nodes", "gmsh wrote no points")?;
        let count = r.whole()?;
        let mut ids = HashMap::with_capacity(count);
        let mut out = Self {
            points: Vec::with_capacity(count),
            bricks: vec![],
            skins: vec![],
        };
        for i in 0..count {
            ids.insert(r.whole()?, i);
            out.points.push(r.place()?);
        }
        r.skip_to("$Elements", "gmsh wrote no elements")?;
        for _ in 0..r.whole()? {
            let _number = r.whole()?;
            let (kind, tags, label) = (r.whole()?, r.whole()?, r.whole()?);
            if tags == 0 || label == 0 {
                return Err(Trouble::Tool(
                    "gmsh wrote an element without a label".into(),
                ));
            }
            for _ in 1..tags {
                r.whole()?;
            }
            let mut corner = || {
                let id = r.whole()?;
                let own = ids.get(&id).copied();
                own.ok_or_else(|| Trouble::Tool(format!("gmsh names a point {id} without a place")))
            };
            match kind {
                9 => {
                    let mut six = [0; 6];
                    for k in &mut six {
                        *k = corner()?;
                    }
                    out.skins.push((six, label - 1));
                }
                11 => {
                    let mut ten = [0; 10];
                    // gmsh counts the last two the other way round
                    for k in [0, 1, 2, 3, 4, 5, 6, 7, 9, 8] {
                        ten[k] = corner()?;
                    }
                    out.bricks.push(ten);
                }
                _ => {
                    return Err(Trouble::Tool(format!(
                        "gmsh wrote an element of kind {kind}"
                    )));
                }
            }
        }
        if out.bricks.is_empty() {
            return Err(Trouble::Tool("gmsh filled the body with nothing".into()));
        }
        Ok(out)
    }

    /// The four corners of a piece
    pub fn corners(&self, brick: usize) -> [Point; 4] {
        std::array::from_fn(|k| self.points[self.bricks[brick][k]])
    }
    /// The volume of a piece
    pub fn size_of(&self, brick: usize) -> f64 {
        let [a, b, c, d] = self.corners(brick);
        (b - a).cross(c - a).dot(d - a) / 6.0
    }
    /// The volume of all pieces
    pub fn volume(&self) -> f64 {
        (0..self.bricks.len()).map(|i| self.size_of(i)).sum()
    }
    /// The way out of a piece of the surface, twice as long as its area
    pub fn skin(&self, six: &[usize; 6]) -> Point {
        let a = self.points[six[0]];
        (self.points[six[1]] - a).cross(self.points[six[2]] - a)
    }
    /// A place on a piece of the surface, by its shares of the second and third corner
    pub fn within(&self, six: &[usize; 6], b: f64, c: f64) -> Point {
        let a = self.points[six[0]];
        a + (self.points[six[1]] - a) * b + (self.points[six[2]] - a) * c
    }
    /// The triangles of the surface
    pub fn triangles(&self) -> Vec<[Point; 3]> {
        self.skins
            .iter()
            .map(|(six, _)| [0, 1, 2].map(|k| self.points[six[k]]))
            .collect()
    }
}
