//! One picture of a design from where somebody wants to look, whether its checks hold or not

use feruscad_kernel::{Affine, V3, in_parallel};
use feruscad_view::{Cut, Drawing, Part, Sheet, SheetError, Side, View, explode_steps};

use crate::design::Design;
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::pictures::{Album, refused};
use crate::piece::Piece;
use crate::place::Plane;
use crate::report::Verdict;
use crate::text::plain;

/// How [`Design::look`] shows a design. The default is the finished object from six sides
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LookOptions {
    /// One side to look from. None is a sheet with several views
    pub side: Option<Side>,
    /// Opens the parts at a plane. With a side, what is nearer to the viewer goes away, and without
    /// one, what lies before the plane does
    pub cut: Option<Plane>,
    /// How far the parts are pulled away from each other, from 0 to 1, as `viewer.html` does it. The
    /// cut goes through the parts where they are then
    pub explode: f64,
    /// Parts to leave out, by their name in the design or in its files. The others stay where they
    /// are
    pub hide: Vec<String>,
}

/// One picture of a design, with what it shows
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Looked {
    /// A PNG file
    pub png: Vec<u8>,
    /// Width in pixels
    pub width: usize,
    /// Height in pixels
    pub height: usize,
    /// What each view is called, such as `front, from -y`, in rows from the top left
    pub views: Vec<String>,
    /// The parts in it, by their names in the files
    pub parts: Vec<Name>,
    /// The parts that [`LookOptions::hide`] leaves out
    pub hidden: Vec<Name>,
    /// What the heading says is wrong, and which parts could not be made
    pub notes: Vec<String>,
}

impl Design {
    /// Draws the finished object as one PNG file, without any of the checks
    ///
    /// [`Verified::pictures`](crate::Verified::pictures) has the pictures of an export. This one is
    /// for a look in between, also at a design that is refused. The same design and options give the
    /// same bytes
    pub fn look(&self, options: &LookOptions) -> Result<Looked> {
        let &LookOptions {
            side,
            cut,
            explode,
            ref hide,
        } = options;
        if !(0.0..=1.0).contains(&explode) {
            let reason = format!("it is {explode}, and has to be from 0 to 1");
            return Err(Fault::new(FaultCode::OutOfRange, "explode", reason));
        }
        let set = self.piece_set();
        let hidden = hidden(&set.pieces, hide)?;
        let bad = set.answers.iter().filter(|a| a.verdict == Verdict::Fails);
        let mut notes: Vec<String> = bad.map(|a| a.text.clone()).collect();
        if set.pieces.is_empty() {
            let fault = Fault::new(FaultCode::NothingLeft, "look", "no part could be made");
            return Err(notes.into_iter().fold(fault, Fault::hint));
        }
        if set.pieces.len() == 1 && explode > 0.0 {
            notes.push("there is one part, so nothing moves apart".into());
        }

        let album = Album::of(self.name().as_str(), &set);
        let boxes: Vec<_> = set.pieces.iter().map(|p| p.placed.bounds()).collect();
        // hidden parts count too, so that the others are where they are with them
        let steps = explode_steps(&boxes).into_iter().zip(&hidden);
        let shown: Vec<(usize, &Piece, V3)> = set
            .pieces
            .iter()
            .enumerate()
            .zip(steps)
            .filter(|(_, (_, is_hidden))| !**is_hidden)
            .map(|((place, p), (step, _))| (place, p, step * explode))
            .collect();
        let parts = in_parallel(&shown, |&(place, p, step)| {
            let part = album.part(p, &p.placed, Affine::shift(step))?;
            Ok(part.with_color_of_place(place))
        });
        let parts = parts.into_iter().collect::<Result<Vec<Part>>>()?;

        let mut title = format!("{}, assembled", self.name());
        if explode > 0.0 && set.pieces.len() > 1 {
            title = format!("{}, exploded {}", self.name(), plain(explode));
        }
        let cut = cut.map(cut_at).transpose()?;
        let sheet = Sheet::new(&title, parts.clone());
        let sheet = match (side, cut) {
            (None, None) => sheet,
            (None, Some(cut)) => sheet.with_views(vec![
                View::Top,
                View::Corner,
                View::Opened(cut),
                View::Front,
                View::Right,
                View::Cut(cut),
            ]),
            (Some(side), cut) => sheet.with_views(side.views(cut)),
        };
        let Drawing {
            picture,
            panes,
            problems,
            ..
        } = sheet.draw().map_err(|e| match e {
            SheetError::CutMisses(cut) => missed(cut, &parts),
            other => refused("look")(other),
        })?;
        notes.extend(problems);
        let named = |wanted: bool| {
            let all = set.pieces.iter().zip(&hidden);
            let own = all.filter(move |(_, is_hidden)| **is_hidden == wanted);
            own.map(|(p, _)| p.name.clone()).collect()
        };
        Ok(Looked {
            width: picture.width(),
            height: picture.height(),
            png: picture.to_png(),
            views: panes.iter().map(|pane| name_of(pane.view())).collect(),
            parts: named(false),
            hidden: named(true),
            notes,
        })
    }
}

fn name_of(view: View) -> String {
    let (name, place) = view.title();
    format!("{}, {place}", name.to_lowercase())
}

/// Which pieces are left out. Each name has to mean one, and one piece has to stay
fn hidden(pieces: &[Piece], names: &[String]) -> Result<Vec<bool>> {
    let is_meant =
        |p: &Piece, name: &String| p.name.as_str() == name || p.item.part().as_str() == name;
    let all: Vec<&str> = pieces.iter().map(|p| p.name.as_str()).collect();
    if let Some(name) = names
        .iter()
        .find(|name| !pieces.iter().any(|p| is_meant(p, name)))
    {
        let fault = Fault::new(
            FaultCode::UnknownPart,
            format!("part {name}"),
            "it cannot be hidden, as the design has no such part",
        );
        return Err(fault.hint(format!("the parts are {}", all.join(", "))));
    }
    let hidden: Vec<bool> = pieces
        .iter()
        .map(|p| names.iter().any(|name| is_meant(p, name)))
        .collect();
    if !hidden.is_empty() && hidden.iter().all(|own| *own) {
        let fault = Fault::new(FaultCode::BadOptions, "look", "all parts are hidden");
        return Err(fault.hint(format!("show one of {}", all.join(", "))));
    }
    Ok(hidden)
}

fn cut_at(plane: Plane) -> Result<Cut> {
    let (through, away) = (plane.0.origin(), plane.0.normal().vector());
    Cut::plane(through, away).map_err(refused("cut"))
}

/// A cut that goes through no part, with where the parts are along its way
fn missed(cut: Cut, parts: &[Part]) -> Fault {
    let away = cut.away();
    let fault = Fault::new(
        FaultCode::OutOfRange,
        "cut",
        "it does not go through the parts",
    );
    let axes = [("x", away.x), ("y", away.y), ("z", away.z)];
    let Some((axis, _)) = axes
        .into_iter()
        .find(|(_, along)| along.abs() > 1.0 - 1e-12)
    else {
        return fault;
    };
    let along = |p: V3| match axis {
        "x" => p.x,
        "y" => p.y,
        _ => p.z,
    };
    let spans = parts.iter().map(|p| {
        let own = p.bounds();
        let [low, high] = [own.low, own.high].map(|p| plain(along(p)));
        format!("{} from {axis} = {low} to {high}", p.name())
    });
    let spans: Vec<String> = spans.take(MOST_SPANS).collect();
    fault.hint(format!("cut through a part: {}", spans.join(", ")))
}

/// So many parts have their place in a hint
const MOST_SPANS: usize = 8;
