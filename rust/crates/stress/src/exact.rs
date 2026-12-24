//! STEP files with exact round faces, read again and held against the surfaces of the part

use std::fmt::Write as _;
use std::path::Path;

use bloodcad_files::{
    PartName, RoundFaces, StepChild, StepFile, StepGroup, StepPart, StepWriteError, read_step,
    write_step,
};
use bloodcad_kernel::{
    Bounds, FaceNumber, Placement, ShapeError, Solid, Surface, Table, Tolerance, V3,
};
use eyre::Result;

use crate::machined::{Machined, MachinedPart};

/// How far a place on a round face of the file may be from the surface of the part, in mm. The edges
/// may miss it by 0.0000001 mm
const EXACT: f64 = 2e-7;

/// How far the two solids may be from each other in mm. A cut through facets lies beside the exact
/// one by their depth, and farther where it is flat
const NEAR: f64 = 0.1;

/// What became of a part in a STEP file
#[derive(Debug, Default)]
pub struct ExactVerdict {
    /// Round faces that are exact
    pub exact: usize,
    /// Round faces that are facets
    pub facets: usize,
    /// Faces over a drawn curve, which are always facets
    pub drawn: usize,
    /// The largest distance of a place on an exact face from the surface of the part, in mm
    pub off: f64,
    /// The largest distance between the part and what the file makes, in mm
    pub away: f64,
    /// Whether the reader refuses the flat facets of the part. That happens to a film of slivers
    /// below 0.00002 mm, which such a file still has right
    pub unread: bool,
    /// Whether the part is too thin for a file
    pub too_thin: bool,
    /// What is wrong
    pub faults: Vec<String>,
}

fn is_round(s: Surface) -> bool {
    matches!(
        s,
        Surface::Cylinder { .. }
            | Surface::Cone { .. }
            | Surface::Sphere { .. }
            | Surface::Torus { .. }
    )
}

/// How far each round surface of `read` is from the nearest one of `made`, over the corners of its
/// facets. Those lie a little under it, where a cut goes through one
fn gaps(made: &Solid, read: &Solid) -> Vec<f64> {
    let known: Vec<Surface> = Table::filled(made.face_count(), ())
        .ids()
        .filter_map(|f: FaceNumber| made.surface(f))
        .filter(|&s| is_round(s))
        .collect();
    let mut corners: Table<FaceNumber, Vec<_>> = Table::filled(read.face_count(), Vec::new());
    for t in read.triangles() {
        corners[read.face_numbers()[t]].extend(read.triangle(t));
    }
    let own = corners.numbered();
    let round = own.filter_map(|(f, corners)| {
        let surface = read.surface(f).filter(|&s| is_round(s))?;
        let over = |&p: &V3| surface.round_gap(p).map(|g| p - g.way * g.off);
        Some(corners.iter().filter_map(over).collect::<Vec<V3>>())
    });
    round
        .map(|over| {
            let off = |s: &Surface| {
                let gaps = over.iter().map(|&p| s.round_gap(p));
                gaps.fold(0.0f64, |most, g| {
                    g.map_or(f64::INFINITY, |g| most.max(g.off.abs()))
                })
            };
            known.iter().map(off).fold(f64::INFINITY, f64::min)
        })
        .collect()
}

fn farthest(from: &Solid, to: &Solid) -> f64 {
    let points = from.points().iter().map(|&p| to.distance_to(p));
    points.fold(0.0, f64::max)
}

/// Writes a part with exact round faces. Gives nothing where it is too thin for a file
fn written(part: &Solid, form: RoundFaces) -> Result<Option<StepFile>, StepWriteError> {
    let shape = part.painted();
    let name = PartName::default;
    let children = vec![StepChild::Part(StepPart {
        name: name(),
        shape: &shape,
        places: vec![Placement::STILL],
    })];
    match write_step(
        &StepGroup {
            name: name(),
            children,
        },
        form,
    ) {
        Ok(file) => Ok(Some(file)),
        Err(StepWriteError::TooThin(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The shells and the Euler number of each body that a file makes
fn holes_of(file: &StepFile) -> Option<Vec<(usize, i64)>> {
    let model = read_step(file.text().as_bytes(), Tolerance::STANDARD).ok()?;
    let own = model.bodies.iter().map(|b| b.solid().ok());
    own.map(|s| s.map(|s| (s.shell_count(), s.euler())))
        .collect()
}

/// Holds the file of a part against the part
pub fn judged(made: &Solid) -> ExactVerdict {
    let mut v = ExactVerdict::default();
    let file = match written(made, RoundFaces::Exact) {
        Ok(Some(file)) => file,
        Ok(None) => {
            v.too_thin = true;
            return v;
        }
        Err(e) => {
            v.faults.push(e.to_string());
            return v;
        }
    };
    let faces = match made.topology() {
        Ok(topology) => topology,
        Err(e) => {
            v.faults.push(e.to_string());
            return v;
        }
    };
    let is_drawn = |s: Surface| matches!(s, Surface::Turned { .. } | Surface::Free);
    let drawn = faces.faces().iter().filter(|f| is_drawn(f.surface()));
    v.drawn = drawn.count();
    v.exact = file.curved.exact;
    v.facets = file.curved.facets.saturating_sub(v.drawn);
    let bodies = match read_step(file.text().as_bytes(), Tolerance::STANDARD) {
        Ok(model) => model.bodies,
        Err(e) => {
            v.faults.push(format!("not read: {e}"));
            return v;
        }
    };
    let read: Result<Vec<&Solid>, _> = bodies.iter().map(|b| b.solid()).collect();
    let read = match read {
        Ok(read) => read,
        Err(_) if v.exact == 0 => {
            v.unread = true;
            return v;
        }
        Err(e) => {
            v.faults.push(format!("no solid: {e:?}"));
            return v;
        }
    };
    let parts = match made.bodies() {
        Ok(parts) => parts,
        Err(limit) => {
            v.faults.push(limit.to_string());
            return v;
        }
    };
    if read.len() != parts.len() {
        v.faults
            .push(format!("{} bodies for {}", read.len(), parts.len()));
        return v;
    }
    let mut rounds = 0;
    for (made, read) in parts.iter().zip(&read) {
        let gaps = gaps(made, read);
        v.off = gaps.iter().fold(v.off, |most, &g| most.max(g));
        rounds += gaps.len();
        v.away = v.away.max(farthest(made, read)).max(farthest(read, made));
    }
    let is_same = |(made, read): (&Solid, &&Solid)| {
        read.shell_count() == made.shell_count() && read.euler() == made.euler()
    };
    if !parts.iter().zip(&read).all(is_same) {
        // a part can have tunnels so narrow that reading closes them. Then its flat facets lose the
        // same ones
        let flat = written(made, RoundFaces::Facets).ok().flatten();
        if flat.and_then(|f| holes_of(&f)) != holes_of(&file) {
            v.faults.push("other shells or tunnels".into());
        }
    }
    if rounds != v.exact {
        v.faults
            .push(format!("{rounds} round faces for {}", v.exact));
    }
    if v.off > EXACT {
        v.faults
            .push(format!("a round face {:.1e} mm off its surface", v.off));
    }
    if v.away > NEAR {
        v.faults.push(format!("{:.4} mm from the part", v.away));
    }
    v
}

/// Makes the part of a seed and judges its file. An error means that there is no such part
pub fn exact_judge(family: Machined, seed: u64) -> Result<ExactVerdict, ShapeError> {
    Ok(judged(&MachinedPart::build(family, seed)?.solid))
}

/// Writes the file of a seed into a folder, for another program to read. Gives a line of what it has
/// to hold: its name, the bodies, faces, volume, area and box, as seen with fine facets
pub fn save_exact(family: Machined, seed: u64, folder: &Path) -> Result<Option<String>> {
    let Ok(part) = MachinedPart::build(family, seed) else {
        return Ok(None);
    };
    let Some(file) = written(&part.solid, RoundFaces::Exact)? else {
        return Ok(None);
    };
    let name = format!("{}-{seed}.step", family.name());
    std::fs::write(folder.join(&name), file.text())?;
    let fine = Tolerance::new(1e-3, 4.0)?;
    let model = read_step(file.text().as_bytes(), fine)?;
    let (mut volume, mut area) = (0.0, 0.0);
    let mut bounds: Option<Bounds> = None;
    for body in &model.bodies {
        let solid = body.solid()?;
        volume += solid.volume_props().volume;
        area += solid.surface_props().area;
        bounds = Some(bounds.map_or(solid.bounds(), |b| b.join(solid.bounds())));
    }
    let mut line = format!(
        "{name} {} {} {volume} {area}",
        model.bodies.len(),
        file.faces
    );
    if let Some(Bounds { low, high }) = bounds {
        for x in [low.x, low.y, low.z, high.x, high.y, high.z] {
            write!(line, " {x}")?;
        }
    }
    Ok(Some(line))
}
