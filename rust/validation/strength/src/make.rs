//! Parts for new cases, made by gmsh from a text in its own language, so that no part comes from the kernel whose
//! solver is judged

use crate::Trouble;
use crate::bench::{Bench, read, write};
use crate::case::Case;
use crate::point::Turn;
use crate::surface::Surface;

/// So many triangles around a full circle, and none smaller than the shape needs
const TAIL: &str = "Mesh.MeshSizeFromCurvature = 32;\nMesh.MeshSizeMax = 1000;\n";

/// The STL file of a body that a text in the language of gmsh describes with OpenCASCADE
pub fn part(geo: &str, bench: &Bench) -> Result<Vec<u8>, Trouble> {
    let text = format!("SetFactory(\"OpenCASCADE\");\n{geo}\n{TAIL}");
    write(&bench.folder.join("made.geo"), text)?;
    bench.run(&[
        "gmsh", "-2", "-format", "stl", "-bin", "-v", "2", "made.geo", "-o", "made.stl",
    ])?;
    let made = Surface::triangles(&read(&bench.folder.join("made.stl"))?)?.oriented()?;
    // the file keeps 32 bits, so this is also what others will read
    let bytes = made.to_stl();
    Surface::read(&bytes)?;
    Ok(bytes)
}

/// The same part and case, lying another way in space. Nothing about the answer changes
pub fn turned(stl: &[u8], case: &Case, turn: Turn, part: &str) -> Result<(Vec<u8>, Case), Trouble> {
    let s = Surface::read(stl)?;
    let points = s.points.iter().map(|a| turn.of(*a)).collect();
    let bytes = Surface { points, ..s }.to_stl();
    Surface::read(&bytes)?;
    let case = Case {
        part: part.into(),
        ..case.turned(turn)
    };
    Ok((bytes, case))
}
