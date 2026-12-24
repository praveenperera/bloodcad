//! Bodies with faces in several filaments

use std::collections::BTreeMap;
use std::sync::Arc;

use bloodcad_kernel::{self as kernel, Affine, ShapeError, Side};

use super::Body;
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::filament::{Color, Filament};
use crate::name::Name;
use crate::painted::Painted;
use crate::piece::Colors;
use crate::solid::Solid;

/// Which filament each face of a body prints with
#[derive(Clone, Debug)]
pub(super) struct Paint {
    /// The solid of the body, with a color for the whole that is the one of its main filament
    shape: kernel::Painted,
    /// In the order of the model, at least two
    filaments: Arc<[Filament]>,
    /// The place of the filament for the inside, which is the one of the body
    main: usize,
    /// For each triangle the place of its filament
    of: Arc<[usize]>,
}

impl Paint {
    /// The same filaments on what an edit left of the shape, or None if only the main one is left
    fn on(&self, shape: kernel::Painted) -> Option<Self> {
        let place_of = |color: kernel::Color| {
            let mut all = self.filaments.iter();
            all.position(|f| kernel::Color::from(f.color()) == color)
        };
        let colors = shape.triangle_colors();
        // the whole has a color, so every face has one of these
        let of = colors.iter().map(|c| c.and_then(place_of));
        let of: Vec<usize> = of.map(|own| own.unwrap_or(self.main)).collect();
        let is_left = |i: &usize| *i == self.main || of.contains(i);
        let left: Vec<usize> = (0..self.filaments.len()).filter(is_left).collect();
        let number = |i: usize| left.partition_point(|&own| own < i);
        (left.len() > 1).then(|| Self {
            filaments: left.iter().map(|&i| self.filaments[i].clone()).collect(),
            main: number(self.main),
            of: of.iter().map(|&i| number(i)).collect(),
            shape,
        })
    }
}

impl Body {
    /// A body with faces in several filaments. Every color that the shape shows needs the filament
    /// with the same color in `filaments`
    ///
    /// The color of the whole shape gives the filament of the inside. Where it has none, that is the
    /// filament of the widest area. The slicer decides how deep the colors of the faces go, so make
    /// letters a body of their own if their depth matters
    pub fn painted(name: &str, shape: &Painted, filaments: &[Filament]) -> Result<Self> {
        let name = Name::new(name)?;
        let refused = |reason: String| {
            let subject = format!("body {name}");
            Fault::new(FaultCode::BadOptions, subject, reason)
        };
        let mut places: BTreeMap<kernel::Color, usize> = BTreeMap::new();
        for (i, f) in filaments.iter().enumerate() {
            if places.insert(f.color().into(), i).is_some() {
                let reason = format!(
                    "it has two filaments in {}, so its faces could have either",
                    f.color()
                );
                return Err(refused(reason));
            }
        }
        let place_of = |color: kernel::Color| {
            places.get(&color).copied().ok_or_else(|| {
                let color = Color::from(color);
                refused(format!(
                    "it shows {color}, and none of its filaments has that color"
                ))
            })
        };
        let whole = shape.kernel().color().map(place_of).transpose()?;
        let colors = shape.kernel().triangle_colors();
        let mut of = Vec::with_capacity(colors.len());
        // the inside shows its color too, also when every face has another one
        let mut is_shown: Vec<bool> = (0..filaments.len()).map(|i| whole == Some(i)).collect();
        for color in colors.iter() {
            let color = color.ok_or_else(|| {
                refused("it has faces without a color".into())
                    .hint("give its shape a color for the rest with `with_color`")
            })?;
            let place = place_of(color)?;
            is_shown[place] = true;
            of.push(place);
        }
        if let Some((f, _)) = filaments
            .iter()
            .zip(is_shown)
            .find(|(_, is_shown)| !is_shown)
        {
            let reason = format!(
                "it has a filament \"{}\" in {}, and no face shows that color",
                f.name(),
                f.color()
            );
            return Err(refused(reason).hint("leave it out, or paint a face with it"));
        }
        let solid = shape.kernel().solid();
        let main = whole.unwrap_or_else(|| widest(&areas(solid, &of, filaments.len())));
        let Some(filament) = filaments.get(main) else {
            return Err(refused("it has no filaments".into()));
        };
        let is_plain = filaments.len() == 1;
        Ok(Self {
            name,
            solid: shape.solid(),
            filament: Some(filament.clone()),
            paint: (!is_plain).then(|| Paint {
                shape: shape.kernel().with_color(filament.color().into()),
                filaments: filaments.into(),
                main,
                of: of.into(),
            }),
        })
    }

    /// All that it prints with, in the order of the model. Empty when nobody chose one
    pub fn filaments(&self) -> Vec<&Filament> {
        match &self.paint {
            Some(paint) => paint.filaments.iter().collect(),
            None => self.filament.iter().collect(),
        }
    }

    /// The same body with every point moved. Its faces keep their filaments
    pub(crate) fn moved(&self, by: Affine) -> std::result::Result<Self, ShapeError> {
        let (solid, paint) = match &self.paint {
            Some(paint) => {
                // a move keeps the numbers of the triangles
                let shape = paint.shape.moved(by)?;
                let solid = shape.solid().clone();
                let paint = paint.clone();
                (solid, Some(Paint { shape, ..paint }))
            }
            None => (self.solid.0.moved(by)?, None),
        };
        Ok(Self {
            solid: Solid(Arc::new(solid)),
            paint,
            ..self.clone()
        })
    }

    /// The same body without the material in `tool`
    ///
    /// The new faces have the filament of the body. A filament whose faces are all gone goes with them
    pub(crate) fn without(&self, tool: &kernel::Solid) -> std::result::Result<Self, ShapeError> {
        let (solid, paint) = match &self.paint {
            Some(paint) => {
                // new faces look like the tool
                let color = paint.filaments[paint.main].color();
                let shape = paint.shape.cut(&tool.painted().with_color(color.into()))?;
                (shape.solid().clone(), paint.on(shape))
            }
            None => (self.solid.0.cut(tool)?, None),
        };
        Ok(Self {
            solid: Solid(Arc::new(solid)),
            paint,
            ..self.clone()
        })
    }

    /// Its shape in the colors of its filaments, or all of it in `other` when it has none
    pub(crate) fn colored(&self, other: Color) -> kernel::Painted {
        if let Some(paint) = &self.paint {
            return paint.shape.clone();
        }
        let color = self.filament.as_ref().map_or(other, Filament::color);
        self.solid.0.painted().with_color(color.into())
    }

    /// The colors of its filaments on its triangles
    pub(crate) fn colors(&self) -> Colors {
        match &self.paint {
            Some(paint) => {
                let color = |&i: &usize| Some(paint.filaments[i].color());
                Colors::Each(paint.of.iter().map(color).collect())
            }
            None => Colors::One(self.filament.as_ref().map(Filament::color)),
        }
    }

    /// The numbers of the triangles of each filament, those of the filament of the body first. None
    /// for a body in one filament
    pub(crate) fn by_filament(&self) -> Option<Vec<(&Filament, Vec<usize>)>> {
        let paint = self.paint.as_ref()?;
        let mut sorted: Vec<(&Filament, Vec<usize>)> =
            paint.filaments.iter().map(|f| (f, Vec::new())).collect();
        for (t, &i) in paint.of.iter().enumerate() {
            sorted[i].1.push(t);
        }
        // the others stay in the order of the model
        sorted[..=paint.main].rotate_right(1);
        Some(sorted)
    }

    /// Whether both have the same shape in the same colors
    pub(crate) fn looks_like(&self, other: &Self) -> bool {
        let color = |b: &Self| b.filament.as_ref().map(Filament::color);
        let is_painted_alike = match (&self.paint, &other.paint) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                let shown = |p: &Paint, i: usize| p.filaments[i].color();
                let mut both = a.of.iter().zip(b.of.iter());
                a.of.len() == b.of.len() && both.all(|(&i, &j)| shown(a, i) == shown(b, j))
            }
            _ => false,
        };
        color(self) == color(other) && self.solid.0.is_same_as(&other.solid.0) && is_painted_alike
    }
}

/// How much area each filament has, doubled
fn areas(solid: &kernel::Solid, of: &[usize], count: usize) -> Vec<f64> {
    let mut areas = vec![0.0; count];
    let at = |h: Side| solid.points()[solid.corners()[h]];
    for (t, &i) in solid.triangles().zip(of) {
        let [a, b, c] = t.sides().map(at);
        areas[i] += (b - a).cross(c - a).len();
    }
    areas
}

/// The place of the largest one, and of the first of several
fn widest(areas: &[f64]) -> usize {
    let mut best = 0;
    for (i, area) in areas.iter().enumerate() {
        if *area > areas[best] {
            best = i;
        }
    }
    best
}

impl Digested for Paint {
    fn digest_into(&self, d: &mut Digester) {
        // the colors of the shape are those of the filaments
        let Self {
            shape: _,
            filaments,
            main,
            of,
        } = self;
        d.text("painted");
        d.count(filaments.len());
        for f in filaments.iter() {
            f.digest_into(d);
        }
        d.count(*main);
        d.count(of.len());
        for same in of.chunk_by(|a, b| a == b) {
            d.count(same[0]);
            d.count(same.len());
        }
    }
}
