//! The command line, as types

use std::ffi::OsString;
use std::path::PathBuf;
use std::str::FromStr;

use clap::builder::{PathBufValueParser, RangedU64ValueParser, TypedValueParser};
use clap::{Parser, ValueEnum};
use feruscad_kernel::{V3, v3};
use feruscad_view::{Cut, NARROWEST, View, WIDEST};
use thiserror::Error;

/// Draws parts as a PNG file, or writes an interactive 3D HTML viewer
///
/// Takes STL files, or one folder with a parts.json, whose parts are shown assembled or on a plate.
/// The exit status is 0 for a picture or viewer, 1 for input that cannot be drawn, and 2 for a
/// wrong command line
#[derive(Debug, Parser)]
#[command(name = "feruscad-view", version)]
pub(crate) struct Args {
    /// STL files, or one folder with a parts.json
    #[arg(required = true, value_name = "PART.stl")]
    pub files: Vec<PathBuf>,
    /// Output file (.png for a rendered sheet, .html for an interactive 3D viewer). Parent folders
    /// are created if missing
    #[arg(short, long, value_name = "OUT.png|OUT.html", value_parser = PathBufValueParser::new().try_map(output_path))]
    pub out: PathBuf,
    /// Shows one plate of a folder on the print bed
    #[arg(long, value_name = "NUMBER")]
    pub plate: Option<u64>,
    /// The views and their order
    #[arg(long, value_name = "LIST", value_delimiter = ',')]
    pub sides: Option<Vec<Side>>,
    /// Where cut and open cut: x, y or z for the middle, x=MM, or NX,NY,NZ@X,Y,Z for a plane through
    /// a point, which takes away the side that the direction points to. A minus before an axis, as
    /// in -x=MM, takes away the other side. Adds a cut to a list of sides that has none
    #[arg(long, value_name = "PLACE", allow_hyphen_values = true)]
    pub cut: Option<CutPlace>,
    /// Width of the picture in pixels (1500 unless given)
    #[arg(long, value_name = "PIXELS", value_parser = RangedU64ValueParser::<usize>::new().range(NARROWEST as u64..=WIDEST as u64))]
    pub size: Option<usize>,
    /// Heading of the picture
    #[arg(long, value_name = "TEXT")]
    pub title: Option<String>,
    /// Draws a part see-through, by its name, or all
    #[arg(long, value_name = "PART")]
    pub see_through: Vec<String>,
    /// Marks faces that lean out more than an angle, 45 degrees if it is left out
    #[arg(long, value_name = "DEGREES", num_args = 0..=1, require_equals = true, default_missing_value = "45", value_parser = angle)]
    pub overhangs: Option<f64>,
    /// Shows only what is around a place, MM millimeters across
    #[arg(long, value_name = "X,Y,Z,MM", allow_hyphen_values = true)]
    pub zoom: Option<Around>,
    /// Marks a place
    #[arg(long, value_name = "X,Y,Z", allow_hyphen_values = true, value_parser = place)]
    pub point: Vec<V3>,
    /// Marks the face nearest to a place
    #[arg(long, value_name = "X,Y,Z", allow_hyphen_values = true, value_parser = place)]
    pub face: Vec<V3>,
    /// Numbers the holes, slots, rounds and the like of one STL file, and lists them
    #[arg(long)]
    pub features: bool,
    /// Draws surfaces that are not closed or inside out, with the fault in red
    #[arg(long)]
    pub flawed: bool,
}

/// Writes `--overhangs 60` as `--overhangs=60`, where the next word is a number and no file
///
/// The angle may be left out, so the parser would not know whose word it is
pub(crate) fn with_joined_angles(words: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    let mut out: Vec<OsString> = Vec::new();
    for word in words {
        let is_number = word.to_str().is_some_and(|w| w.parse::<f64>().is_ok());
        match out.last_mut() {
            Some(last) if is_number && last == "--overhangs" => {
                last.push("=");
                last.push(word);
            }
            _ => out.push(word),
        }
    }
    out
}

/// What is wrong with a value
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub(crate) enum BadValue {
    #[error("an output file ends in .png or .html")]
    NoPicture,
    #[error("it needs {0} numbers with commas between them")]
    Numbers(usize),
    #[error("an angle is from 0 to 90 degrees")]
    Angle,
    #[error("a cut is x, y, z, x=MM or NX,NY,NZ@X,Y,Z")]
    Cut,
}

/// A swapped file name must not cost the mesh
fn output_path(path: PathBuf) -> Result<PathBuf, BadValue> {
    let is_valid = path.extension().is_some_and(|e| e == "png" || e == "html");
    is_valid.then_some(path).ok_or(BadValue::NoPicture)
}

fn numbers<const N: usize>(text: &str) -> Result<[f64; N], BadValue> {
    let read = |word: &str| word.parse().ok().filter(|x: &f64| x.is_finite());
    let list: Option<Vec<f64>> = text.split(',').map(read).collect();
    list.and_then(|list| list.try_into().ok())
        .ok_or(BadValue::Numbers(N))
}

fn place(text: &str) -> Result<V3, BadValue> {
    let [x, y, z] = numbers(text)?;
    Ok(v3(x, y, z))
}

fn angle(text: &str) -> Result<f64, BadValue> {
    let angle = text.parse().ok().filter(|x| (0.0..=90.0).contains(x));
    angle.ok_or(BadValue::Angle)
}

/// A place with a size around it
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Around {
    pub place: V3,
    pub size: f64,
}

impl FromStr for Around {
    type Err = BadValue;

    fn from_str(text: &str) -> Result<Self, BadValue> {
        let [x, y, z, size] = numbers(text)?;
        let place = v3(x, y, z);
        Ok(Self { place, size })
    }
}

/// A view by its name, before anybody knows where a cut goes
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Side {
    Top,
    Corner,
    Under,
    Front,
    Right,
    Back,
    Left,
    Bottom,
    Cut,
    Open,
}

impl Side {
    /// The view, where `cut` is where cuts go. Nothing for a cut without a place
    pub fn view(self, cut: Option<Cut>) -> Option<View> {
        Some(match self {
            Self::Top => View::Top,
            Self::Corner => View::Corner,
            Self::Under => View::Under,
            Self::Front => View::Front,
            Self::Right => View::Right,
            Self::Back => View::Back,
            Self::Left => View::Left,
            Self::Bottom => View::Bottom,
            Self::Cut => View::Cut(cut?),
            Self::Open => View::Opened(cut?),
        })
    }
}

/// An axis to cut across
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Across {
    X,
    Y,
    Z,
}

impl Across {
    /// The cut through a point
    pub fn through(self, p: V3) -> Cut {
        self.at(match self {
            Self::X => p.x,
            Self::Y => p.y,
            Self::Z => p.z,
        })
    }

    /// The cut at this place on the axis
    pub fn at(self, place: f64) -> Cut {
        match self {
            Self::X => Cut::x(place),
            Self::Y => Cut::y(place),
            Self::Z => Cut::z(place),
        }
    }
}

/// Where a cut goes, before the size of the parts is known
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum CutPlace {
    Middle { across: Across, flipped: bool },
    Plane(Cut),
}

impl CutPlace {
    fn flipped(self) -> Self {
        match self {
            Self::Middle { across, flipped } => Self::Middle {
                across,
                flipped: !flipped,
            },
            Self::Plane(cut) => Self::Plane(cut.flipped()),
        }
    }
}

impl FromStr for CutPlace {
    type Err = BadValue;

    fn from_str(text: &str) -> Result<Self, BadValue> {
        if let Some((away, through)) = text.split_once('@') {
            let cut = Cut::plane(place(through)?, place(away)?);
            return cut.map(Self::Plane).map_err(|_| BadValue::Cut);
        }
        // a minus before the axis takes the other side away
        if let Some(rest) = text.strip_prefix('-') {
            return rest.parse().map(Self::flipped);
        }
        let (axis, at) = match text.split_once('=') {
            Some((axis, at)) => (axis, Some(at)),
            None => (text, None),
        };
        let across = match axis {
            "x" => Across::X,
            "y" => Across::Y,
            "z" => Across::Z,
            _ => return Err(BadValue::Cut),
        };
        let Some(at) = at else {
            let flipped = false;
            return Ok(Self::Middle { across, flipped });
        };
        let [at] = numbers(at)?;
        Ok(Self::Plane(across.at(at)))
    }
}

#[cfg(test)]
mod tests {
    use clap::error::ErrorKind::{
        ArgumentConflict, InvalidValue, MissingRequiredArgument, UnknownArgument, ValueValidation,
    };

    use super::*;

    fn parse(line: &str) -> Result<Args, clap::Error> {
        let words = std::iter::once("view").chain(line.split(' '));
        Args::try_parse_from(with_joined_angles(words.map(OsString::from)))
    }

    #[test]
    fn a_command_line_is_taken_whole_or_refused_by_name() {
        for (line, kind, name) in [
            ("a.stl", MissingRequiredArgument, "--out"),
            ("-o a.png", MissingRequiredArgument, "PART.stl"),
            ("a.stl -o", InvalidValue, "--out"),
            ("a.stl -o b.stl", ValueValidation, "b.stl"),
            ("a.stl -o a.png --spin 3", UnknownArgument, "--spin"),
            ("a.stl -o a.png --spin=3", UnknownArgument, "--spin"),
            ("a.stl -o a.png --sides front,rear", InvalidValue, "rear"),
            ("a.stl -o a.png --size 100", ValueValidation, "100"),
            ("a.stl -o a.png --size 3001", ValueValidation, "3001"),
            ("a.stl -o a.png --cut w=3", ValueValidation, "w=3"),
            ("a.stl -o a.png --cut x=one", ValueValidation, "x=one"),
            (
                "a.stl -o a.png --cut 0,0,0@1,2,3",
                ValueValidation,
                "0,0,0@1,2,3",
            ),
            ("a.stl -o a.png --point 1,2", ValueValidation, "1,2"),
            ("a.stl -o a.png --point 1,2,inf", ValueValidation, "1,2,inf"),
            ("a.stl -o a.png --zoom=1,2", ValueValidation, "1,2"),
            ("a.stl -o a.png --overhangs 91", ValueValidation, "91"),
            ("a.stl -o a.png --overhangs -5", ValueValidation, "-5"),
            ("a.stl -o a.png --overhangs=steep", ValueValidation, "steep"),
            (
                "a.stl -o a.png --overhangs=",
                ValueValidation,
                "--overhangs",
            ),
            (
                "a.stl -o a.png --size 900 --size 901",
                ArgumentConflict,
                "--size",
            ),
        ] {
            let refused = parse(line).unwrap_err();
            assert_eq!(refused.kind(), kind, "{line}: {refused}");
            assert!(refused.to_string().contains(name), "{line}: {refused}");
        }
        // a switch takes no value
        assert!(parse("a.stl -o a.png --flawed=yes").is_err());
    }

    #[test]
    fn values_may_follow_a_space_or_an_equals_sign() {
        let e = parse("a.stl -o a.png --zoom=-104,0,343,30 --cut=z=4").unwrap();
        let (place, size) = (v3(-104.0, 0.0, 343.0), 30.0);
        assert_eq!(e.zoom, Some(Around { place, size }));
        assert_eq!(e.cut, Some(CutPlace::Plane(Cut::z(4.0))));
        assert_eq!(e.size, None);
        let r = parse("a.stl --overhangs b.stl -o x.png --cut -z=4 --size 1200").unwrap();
        assert_eq!(r.files, [PathBuf::from("a.stl"), PathBuf::from("b.stl")]);
        assert_eq!((r.overhangs, r.size), (Some(45.0), Some(1200)));
        assert_eq!(r.cut, Some(CutPlace::Plane(Cut::z(4.0).flipped())));
        for line in ["--overhangs=60", "--overhangs 60"] {
            let r = parse(&format!("a.stl -o a.png {line}")).unwrap();
            assert_eq!(r.overhangs, Some(60.0));
        }
        let r = parse("a.stl -o a.png --sides top,open --cut -y").unwrap();
        assert_eq!(r.sides, Some(vec![Side::Top, Side::Open]));
        let flipped = CutPlace::Middle {
            across: Across::Y,
            flipped: true,
        };
        assert_eq!(r.cut, Some(flipped));
        let slant = Cut::plane(v3(1.0, 2.0, 3.0), v3(-1.0, 0.0, 1.0)).unwrap();
        let r = parse("a.stl -o a.png --cut -1,0,1@1,2,3").unwrap();
        assert_eq!(r.cut, Some(CutPlace::Plane(slant)));
    }
}
