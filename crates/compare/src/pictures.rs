//! Pictures of two engines, pixel by pixel

use std::collections::BTreeSet;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};

use png::{BitDepth, ColorType, Decoder, DecodingError};
use serde::Serialize;

use crate::asked::Limit;
use crate::finding::Verdict;

/// Most pixels of a picture, so that a wrong file cannot fill the memory
const MOST_PIXELS: usize = 100_000_000;

/// Why two pictures or folders cannot be compared
#[derive(Debug, thiserror::Error)]
pub enum PictureProblem {
    /// A file or folder that cannot be read
    #[error("{}: {source}", path.display())]
    #[expect(missing_docs, reason = "the message says it")]
    File { path: PathBuf, source: io::Error },
    /// A file that is no PNG file
    #[error("{}: {source}", path.display())]
    #[expect(missing_docs, reason = "the message says it")]
    NoPicture {
        path: PathBuf,
        source: DecodingError,
    },
    /// Colors with gray, transparent or 16-bit parts, which no engine writes
    #[error("{}: not three colors of 8 bits", .0.display())]
    OtherColors(PathBuf),
    /// More pixels than any engine draws
    #[error("{}: more than {MOST_PIXELS} pixels", .0.display())]
    TooLarge(PathBuf),
}

/// Red, green and blue of all pixels, row by row from the top
struct Pixels {
    size: [u32; 2],
    data: Vec<[u8; 3]>,
}

impl Pixels {
    fn read(path: &Path) -> Result<Self, PictureProblem> {
        let no_picture = |source| PictureProblem::NoPicture {
            path: path.to_owned(),
            source,
        };
        let file = File::open(path).map_err(|source| PictureProblem::File {
            path: path.to_owned(),
            source,
        })?;
        let mut reader = Decoder::new(BufReader::new(file))
            .read_info()
            .map_err(no_picture)?;
        if reader.output_color_type() != (ColorType::Rgb, BitDepth::Eight) {
            return Err(PictureProblem::OtherColors(path.to_owned()));
        }
        let info = reader.info();
        let size = [info.width, info.height];
        let count = size.iter().map(|n| *n as usize).product();
        if count > MOST_PIXELS {
            return Err(PictureProblem::TooLarge(path.to_owned()));
        }
        let mut data = vec![[0; 3]; count];
        reader
            .next_frame(data.as_flattened_mut())
            .map_err(no_picture)?;
        Ok(Self { size, data })
    }
}

/// What two pictures have in common
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", tag = "found")]
pub enum PictureAnswer {
    /// Only one of the folders has it
    Alone,
    /// Another width or height, in pixels
    #[expect(missing_docs, reason = "the variant explains them")]
    OtherSize { first: [u32; 2], second: [u32; 2] },
    /// The same size
    Pixels {
        /// Width and height
        size: [u32; 2],
        /// Pixels with the same color in both
        same: usize,
        /// Pixels with another color
        different: usize,
        /// The largest difference of red, green or blue, of 255
        largest: u8,
        /// The left, top, right and bottom of all pixels that differ
        around: Option<[u32; 4]>,
    },
}

/// The answers for all pictures by their file names
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PictureAnswers {
    /// The name of each picture and what was found
    pub pictures: Vec<(String, PictureAnswer)>,
    /// Most pixels of a picture that may differ
    pub most: Limit,
}

impl PictureAnswers {
    /// Whether every picture has at most so many different pixels as were asked for
    pub fn verdict(&self) -> Verdict {
        let holds = |a: &PictureAnswer, most: f64| match a {
            PictureAnswer::Pixels { different, .. } => *different as f64 <= most,
            PictureAnswer::Alone | PictureAnswer::OtherSize { .. } => false,
        };
        let count = self.pictures.len();
        let (holds, not_judged) = match self.most {
            Limit::Any => (0, count),
            Limit::Most(most) => {
                let good = self.pictures.iter().filter(|(_, a)| holds(a, most));
                (good.count(), 0)
            }
        };
        match count - holds - not_judged {
            _ if count == 0 => Verdict::NothingToCompare,
            0 => Verdict::Agree { holds, not_judged },
            fails => Verdict::Differ {
                holds,
                fails,
                undecided: 0,
                unproven: 0,
                not_judged,
            },
        }
    }
}

impl fmt::Display for PictureAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Alone => write!(f, "only one of the folders has it"),
            Self::OtherSize {
                first: [w, h],
                second: [x, y],
            } => write!(f, "{w} x {h} and {x} x {y} pixels"),
            Self::Pixels {
                size: [w, h],
                same,
                different,
                largest,
                around,
            } => {
                write!(
                    f,
                    "{w} x {h} pixels, {same} the same, {different} different"
                )?;
                if let Some([left, top, right, bottom]) = around {
                    write!(
                        f,
                        " by up to {largest} of 255, from ({left}, {top}) to ({right}, {bottom})"
                    )?;
                }
                Ok(())
            }
        }
    }
}

impl fmt::Display for PictureAnswers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, answer) in &self.pictures {
            writeln!(f, "{name}: {answer}")?;
        }
        let sums = self.pictures.iter().filter_map(|(_, a)| match a {
            PictureAnswer::Pixels {
                same, different, ..
            } => Some([*same, *different]),
            PictureAnswer::Alone | PictureAnswer::OtherSize { .. } => None,
        });
        let [same, different] = sums.fold([0; 2], |[a, b], [c, d]| [a + c, b + d]);
        let count = self.pictures.len();
        write!(
            f,
            "{count} pictures, {same} pixels the same, {different} different"
        )
    }
}

fn compared(first: &Path, second: &Path) -> Result<PictureAnswer, PictureProblem> {
    let (a, b) = (Pixels::read(first)?, Pixels::read(second)?);
    if a.size != b.size {
        return Ok(PictureAnswer::OtherSize {
            first: a.size,
            second: b.size,
        });
    }
    let (mut different, mut largest) = (0, 0);
    let mut around: Option<[u32; 4]> = None;
    for (i, (one, two)) in a.data.iter().zip(&b.data).enumerate() {
        if one == two {
            continue;
        }
        different += 1;
        let off = one.iter().zip(two).map(|(a, b)| a.abs_diff(*b)).max();
        largest = largest.max(off.unwrap_or(0));
        let wide = a.size[0] as usize;
        let (x, y) = ((i % wide) as u32, (i / wide) as u32);
        let [left, top, right, bottom] = around.unwrap_or([x, y, x, y]);
        around = Some([left.min(x), top.min(y), right.max(x), bottom.max(y)]);
    }
    Ok(PictureAnswer::Pixels {
        size: a.size,
        same: a.data.len() - different,
        different,
        largest,
        around,
    })
}

/// The names of the PNG files of a folder
fn pictures_in(folder: &Path) -> Result<BTreeSet<PathBuf>, PictureProblem> {
    let failed = |source| PictureProblem::File {
        path: folder.to_owned(),
        source,
    };
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(folder).map_err(failed)? {
        let name = PathBuf::from(entry.map_err(failed)?.file_name());
        if name.extension().is_some_and(|e| e == "png") {
            names.insert(name);
        }
    }
    Ok(names)
}

/// Compares two PNG files, or all of two folders by their names
pub fn compare_pictures(
    first: &Path,
    second: &Path,
    most: Limit,
) -> Result<PictureAnswers, PictureProblem> {
    let pictures = if first.is_dir() && second.is_dir() {
        let (one, two) = (pictures_in(first)?, pictures_in(second)?);
        let answer = |name: &PathBuf| {
            let answer = if one.contains(name) && two.contains(name) {
                compared(&first.join(name), &second.join(name))?
            } else {
                PictureAnswer::Alone
            };
            Ok((name.display().to_string(), answer))
        };
        one.union(&two).map(answer).collect::<Result<_, _>>()?
    } else {
        vec![(first.display().to_string(), compared(first, second)?)]
    };
    Ok(PictureAnswers { pictures, most })
}
