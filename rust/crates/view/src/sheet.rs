//! Several views of the same parts on one picture

pub(crate) mod heading;
pub(crate) mod layout;

use std::sync::{Mutex, PoisonError};

use feruscad_kernel::{V3, in_parallel};

use crate::camera::{Cut, View};
use crate::error::SheetError;
use crate::ink::FINE;
use crate::layer::Spare;
use crate::overlap::Overlap;
use crate::pane::{Drawn, Frame, Pane};
use crate::part::{Part, usual_cut};
use crate::picture::{BEHIND, MOST_PIXELS, Picture};
use crate::scene::{Bed, Marked, Scene, Spot, Zoom};
use crate::sheet::heading::Heading;
use crate::sheet::layout::Table;
use crate::words::place;

/// Smallest width of a sheet in pixels
pub const NARROWEST: usize = 900;
/// Largest width of a sheet in pixels
pub const WIDEST: usize = 3000;
/// Most views of a sheet
pub const MOST_VIEWS: usize = 12;

/// Width of a sheet that nobody chose
const USUAL_WIDTH: usize = 1500;

/// Samples of views that are drawn at the same time. A sample takes 13 bytes, and 25 with a
/// see-through part
const MOST_SAMPLES: usize = 60_000_000;

/// Which views a sheet has
#[derive(Clone, Debug)]
enum Shown {
    /// Top, two corners, front, right and [`usual_cut`]
    Usual,
    /// Two corners and [`usual_cut`]
    Brief,
    /// These, in this order
    Chosen(Vec<View>),
}

/// Several views of the same parts, with names, sizes, rulers and marks
#[derive(Clone, Debug)]
pub struct Sheet {
    title: String,
    parts: Vec<Part>,
    views: Shown,
    width: usize,
    spots: Vec<Spot>,
    bed: Option<Bed>,
    zoom: Option<Zoom>,
}

/// A finished sheet with what was found while drawing it
#[derive(Clone, Debug)]
pub struct Drawing {
    /// The pixels
    pub picture: Picture,
    /// Where each view is
    pub panes: Vec<Pane>,
    /// Where parts are in the same place
    pub overlaps: Vec<Overlap>,
    /// Everything that is wrong, as written in the heading of the picture
    pub problems: Vec<String>,
}

impl Sheet {
    /// A sheet with six views: top, two corners, front, right and [`usual_cut`], if there is one
    pub fn new(title: &str, parts: Vec<Part>) -> Self {
        Self {
            title: title.to_owned(),
            parts,
            views: Shown::Usual,
            width: USUAL_WIDTH,
            spots: Vec::new(),
            bed: None,
            zoom: None,
        }
    }

    /// Shows these views instead, in this order
    #[must_use]
    pub fn with_views(self, views: Vec<View>) -> Self {
        Self {
            views: Shown::Chosen(views),
            ..self
        }
    }

    /// Shows only the two corners and [`usual_cut`], for one of several sheets that
    /// [`stacked`](crate::stacked) joins
    #[must_use]
    pub fn brief(self) -> Self {
        Self {
            views: Shown::Brief,
            ..self
        }
    }

    /// Sets the width in pixels, from [`NARROWEST`] to [`WIDEST`]. The height follows from the views
    #[must_use]
    pub fn with_width(self, width: usize) -> Self {
        Self { width, ..self }
    }

    /// Marks a place with a numbered ring that shows through everything
    #[must_use]
    pub fn with_point(mut self, at: V3) -> Self {
        let asked = self.spots.iter().filter(|s| s.marked == Marked::Asked);
        let number = asked.count() + 1;
        self.spots.push(Spot {
            at,
            name: format!("P{number}"),
            words: place(at),
            marked: Marked::Asked,
        });
        self
    }

    /// Marks a place like [`with_point`](Self::with_point), with a name of its own, and says in the
    /// heading what is there
    #[must_use]
    pub fn with_note(mut self, at: V3, name: &str, words: &str) -> Self {
        self.spots.push(Spot {
            at,
            name: name.to_owned(),
            words: words.to_owned(),
            marked: Marked::Found,
        });
        self
    }

    /// Draws the outline of a print bed below the parts
    #[must_use]
    pub fn on_bed(self, bed: Bed) -> Self {
        let bed = Some(bed);
        Self { bed, ..self }
    }

    /// Shows only what is around a place, `size` mm across, in every view
    #[must_use]
    pub fn zoomed(self, place: V3, size: f64) -> Self {
        let zoom = Some(Zoom { place, size });
        Self { zoom, ..self }
    }

    /// Draws all views. The same sheet always gives the same picture
    pub fn draw(&self) -> Result<Drawing, SheetError> {
        if self.parts.is_empty() {
            return Err(SheetError::NoParts);
        }
        if self.spots.iter().any(|s| !s.at.is_in_reach()) {
            return Err(SheetError::BadPoint);
        }
        if !(NARROWEST..=WIDEST).contains(&self.width) {
            return Err(SheetError::BadWidth);
        }
        let scene = Scene::new(&self.parts, self.bed, &self.spots, self.zoom)?;
        let views = self.chosen_views(&scene)?;

        let table = Table::new(self.width, views.len());
        let frames = table.lay_out(&views, &scene);
        let below: usize = frames
            .chunks(table.columns)
            .map(|row| row[0].height + table.gap)
            .sum();
        let head = |problems: &[String]| {
            let head = Heading::new(&scene, &views, problems, self.width, table.size);
            let height = head.height() + below;
            if self.width * height > MOST_PIXELS {
                return Err(SheetError::TooLarge);
            }
            Ok((head, height))
        };
        let mut problems = scene.problems();
        // a heading that is too long is known before anything is drawn
        head(&problems)?;

        let drawn = draw_all(&frames, &scene)?;
        // nothing outside a closed part can see its inner side. Single samples at an outline are
        // rounding, and do not count. A flawed part says so already
        let views_from_outside = drawn
            .iter()
            .zip(&frames)
            .filter(|(_, f)| f.view.cut().is_none());
        if !scene.is_flawed() && views_from_outside.into_iter().any(|(d, _)| d.inner > 8) {
            let what = "the inner side of a surface shows, so a part is partly inside out";
            problems.push(what.to_owned());
        }

        let (head, height) = head(&problems)?;
        let mut picture = Picture::blank(self.width, height, BEHIND);
        head.draw(&mut picture, &self.title);
        let mut panes = Vec::with_capacity(frames.len());
        let mut top = head.height();
        let mut all = frames.into_iter().zip(drawn);
        loop {
            let mut row = all.by_ref().take(table.columns).enumerate().peekable();
            let Some((_, (first, _))) = row.peek() else {
                break;
            };
            let below = top + first.height + table.gap;
            for (column, (frame, drawn)) in row {
                let left = table.gap + column * (table.wide + table.gap);
                picture.place(left, top, &drawn.picture);
                panes.push(Pane::new(left, top, frame));
            }
            top = below;
        }
        Ok(Drawing {
            picture,
            panes,
            overlaps: scene.overlaps,
            problems,
        })
    }

    /// The views of this sheet, whose cuts all go through a part
    fn chosen_views(&self, scene: &Scene) -> Result<Vec<View>, SheetError> {
        let with_cut = |views: &[View]| {
            let cut = usual_cut(&self.parts).filter(|c| scene.is_cut_by(*c));
            views.iter().copied().chain(cut.map(View::Cut)).collect()
        };
        let views: Vec<View> = match &self.views {
            Shown::Usual => with_cut(&[
                View::Top,
                View::Corner,
                View::Under,
                View::Front,
                View::Right,
            ]),
            Shown::Brief => with_cut(&[View::Corner, View::Under]),
            Shown::Chosen(views) => views.clone(),
        };
        if views.is_empty() {
            return Err(SheetError::NoViews);
        }
        if views.len() > MOST_VIEWS {
            return Err(SheetError::TooManyViews);
        }
        let mut cuts = views.iter().filter_map(|v| v.cut());
        match cuts.find(|c: &Cut| !scene.is_cut_by(*c)) {
            Some(cut) => Err(SheetError::CutMisses(cut)),
            None => Ok(views),
        }
    }
}

/// Draws the views on as many threads as there is memory for
fn draw_all(frames: &[Frame], scene: &Scene) -> Result<Vec<Drawn>, SheetError> {
    let samples = |f: &Frame| f.width * f.height * FINE * FINE;
    let largest = frames.iter().map(samples).max().unwrap_or(1).max(1);
    let mut all = Vec::with_capacity(frames.len());
    let spares = Mutex::new(Vec::<Spare>::new());
    let spares = || spares.lock().unwrap_or_else(PoisonError::into_inner);
    for some in frames.chunks((MOST_SAMPLES / largest).max(1)) {
        let drawn = in_parallel(some, |f| {
            // names and marks go on before the view has its place, so that none can leave it
            let mut spare = spares().pop().unwrap_or_default();
            let mut drawn = f.draw(scene, &mut spare)?;
            spares().push(spare);
            f.annotate(&mut drawn.picture, scene);
            Ok::<_, SheetError>(drawn)
        });
        for d in drawn {
            all.push(d?);
        }
    }
    Ok(all)
}
