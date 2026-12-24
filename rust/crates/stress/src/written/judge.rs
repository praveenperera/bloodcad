//! What a reader makes of a file, against what was written

use std::time::{Duration, Instant};

use bloodcad_files::{
    DxfOptions, FileUnit, ImportError, PictureChannel, PictureError, SvgScale, read_dxf, read_glb,
    read_height_picture, read_obj, read_stl, read_svg, read_threemf,
};
use bloodcad_kernel::{Mesh, Profile};

use super::{Contents, Written};

/// The longest time for one of these small files. A reader that takes longer has no limit somewhere
const LONGEST: Duration = Duration::from_secs(5);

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
    }
}

/// Whether two numbers agree as far as the format holds them
fn is_near(a: f64, b: f64) -> bool {
    // 32-bit places are off by up to a ten millionth of 200 mm on parts of 1 mm
    (a - b).abs() <= 1e-4 * a.abs().max(b.abs())
}

/// Reads the file of a seed. A whole one has to hold what was written, and a damaged one has to be
/// read or refused in a short time
pub fn file_judge(format: Written, seed: u64) -> FileVerdict {
    let sample = format.sample(seed);
    let start = Instant::now();
    let found = found(format, &sample.bytes);
    let took = start.elapsed();
    let fault = match (&found, sample.contents) {
        _ if took > LONGEST => Some(format!("took {took:?}")),
        (_, None) => None,
        (Err(e), Some(_)) => Some(format!("refused: {e}")),
        (Ok(found), Some(wanted)) => {
            let agrees = match (*found, wanted) {
                (
                    Contents::Parts {
                        count: a,
                        volume: v,
                    },
                    Contents::Parts {
                        count: b,
                        volume: w,
                    },
                ) => a == b && is_near(v, w),
                (Contents::Area(a), Contents::Area(b)) => is_near(a, b),
                (
                    Contents::Heights { columns: a, sum: s },
                    Contents::Heights { columns: b, sum: t },
                ) => a == b && is_near(s, t),
                _ => false,
            };
            (!agrees).then(|| format!("{found:?} instead of {wanted:?}"))
        }
    };
    FileVerdict {
        is_refused: found.is_err(),
        fault,
    }
}
