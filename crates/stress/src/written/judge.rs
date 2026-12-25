//! What a reader makes of a file, against what was written

use std::time::{Duration, Instant};

use feruscad_files::{
    DxfOptions, FileUnit, ImportError, PictureChannel, PictureError, SvgScale, read_dxf, read_glb,
    read_height_picture, read_obj, read_stl, read_svg, read_threemf,
};
use feruscad_kernel::{Mesh, Profile};

use super::{Contents, Written, step};

/// The longest time for one of these small files, on a machine that has other work too. A reader that
/// takes longer has no limit somewhere
const LONGEST: Duration = Duration::from_secs(30);

/// How a reader did on one file
#[derive(Clone, Debug, Default)]
pub struct FileVerdict {
    /// Damaged files that were refused
    pub is_refused: bool,
    /// What is wrong
    pub fault: Option<String>,
}

/// Reads a file into the numbers that its writer knows
fn found(format: Written, data: &[u8]) -> Result<Contents, String> {
    let words = |e: ImportError| e.to_string();
    let parts = |all: Vec<&Mesh>| Contents::Parts {
        count: all.len(),
        volume: all.iter().map(|m| m.volume()).sum(),
    };
    let area = |all: &[Profile]| Contents::Area(all.iter().map(Profile::area).sum());
    match format {
        Written::Stl | Written::StlText => {
            let mesh = read_stl(data, FileUnit::Millimeter).map_err(words)?;
            Ok(parts(vec![&mesh]))
        }
        Written::Obj => {
            let all = read_obj(data, FileUnit::Millimeter).map_err(words)?;
            Ok(parts(all.iter().map(|p| &p.mesh).collect()))
        }
        Written::Glb => {
            let file = read_glb(data, FileUnit::Meter).map_err(words)?;
            Ok(parts(file.parts.iter().map(|p| p.mesh.mesh()).collect()))
        }
        Written::ThreeMf => {
            let file = read_threemf(data).map_err(words)?;
            Ok(parts(file.parts.iter().map(|p| p.mesh.mesh()).collect()))
        }
        Written::Dxf => {
            let file = read_dxf(data, &DxfOptions::default()).map_err(words)?;
            Ok(area(file.drawing().map_err(words)?.profiles()))
        }
        Written::Svg => {
            let file = read_svg(data, SvgScale::FromFile).map_err(words)?;
            Ok(area(file.drawing().map_err(words)?.profiles()))
        }
        Written::Picture => {
            let words = |e: PictureError| e.to_string();
            let read = read_height_picture(data, PictureChannel::Gray).map_err(words)?;
            Ok(Contents::Heights {
                columns: read.columns(),
                sum: read.rows().flatten().sum(),
            })
        }
        Written::Step => unreachable!("bodies have a judge of their own"),
    }
}

/// Whether two numbers agree as far as the format holds them
fn is_near(a: f64, b: f64) -> bool {
    // 32-bit places are off by up to a ten millionth of 200 mm on parts of 1 mm
    (a - b).abs() <= 1e-4 * a.abs().max(b.abs())
}

/// What differs between two contents, in words
fn difference(found: &Contents, wanted: &Contents) -> Option<String> {
    use Contents::{Area, Heights, Parts};
    let agrees = match (found, wanted) {
        (
            Parts {
                count: a,
                volume: v,
            },
            Parts {
                count: b,
                volume: w,
            },
        ) => a == b && is_near(*v, *w),
        (Area(a), Area(b)) => is_near(*a, *b),
        (Heights { columns: a, sum: s }, Heights { columns: b, sum: t }) => {
            a == b && is_near(*s, *t)
        }
        _ => false,
    };
    (!agrees).then(|| format!("{found:?} instead of {wanted:?}"))
}

/// Reads the file of a seed. A whole one has to hold what was written, and a damaged one has to be
/// read or refused in a short time
pub fn file_judge(format: Written, seed: u64) -> FileVerdict {
    let sample = format.sample(seed);
    let wanted = sample.contents.as_ref();
    let start = Instant::now();
    // what is wrong in a file that was read, or why it was refused
    let judged = match (format, wanted) {
        (Written::Step, Some(Contents::Bodies(bodies))) => {
            step::judged(&sample.bytes, Some(bodies))
        }
        (Written::Step, _) => step::judged(&sample.bytes, None),
        _ => found(format, &sample.bytes).map(|f| wanted.and_then(|w| difference(&f, w))),
    };
    let took = start.elapsed();
    let is_refused = judged.is_err();
    let fault = match judged {
        _ if took > LONGEST => Some(format!("took {took:?}")),
        Ok(fault) => fault,
        Err(e) => wanted.map(|_| format!("refused: {e}")),
    };
    FileVerdict { is_refused, fault }
}
