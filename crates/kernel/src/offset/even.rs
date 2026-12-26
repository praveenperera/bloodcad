//! Layers over a surface without tiny steps

use crate::budget::Limit;
use crate::faces::chords::Chords;
use crate::ids::{Id, Table, Triangle};
use crate::offset::layer::{Layer, LayerSpec};
use crate::solid::{Draft, Solid};
use crate::surface::Surface;

/// Steps in a surface that are lower than this come from facets, as multiples of the tolerance to
/// try in turn
///
/// Where two round faces meet, the facets of each stand off by up to the tolerance
const FACET_STEPS: [f64; 2] = [2.0, 1.0];

/// How far the surface may move for that, as multiples of the tolerance to try in turn. The proof
/// measures from where it was
const EVEN_MOVES: [f64; 2] = [1.0, 2.0];

/// What may bend so that a tiny step goes away
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stay {
    /// No facet of a flat face, a cylinder or a cone, as beside a ridge whose end moves. A step
    /// that would remain ends the try
    Flat,
    /// Nothing. The ends of ridges may move aside by up to the tolerance
    Loose,
}

/// A solid without tiny steps, and what a layer needs to grow from it
pub(super) struct EvenBase {
    solid: Solid,
    kept: Table<Triangle, bool>,
    spec: LayerSpec,
}

impl EvenBase {
    pub(super) fn layer(&self) -> Layer<'_> {
        Layer {
            solid: &self.solid,
            kept: &self.kept,
            spec: self.spec,
        }
    }
}

/// How low a step has to be to go away, and how far the surface may move for it, in mm
#[derive(Clone, Copy)]
struct EvenLimits {
    step: f64,
    most: f64,
}

impl Layer<'_> {
    /// The same layer over a surface without tiny steps. `None` when it has none
    ///
    /// Along the seam of a round, facets that miss each other by a few thousandths of a millimeter
    /// leave narrow triangles that stand upright. Each would get rounds as large as the depth of
    /// the layer, with thousands of triangles, and none of them shows in the result
    pub(super) fn evened(self, stay: Stay) -> Result<Option<EvenBase>, Limit> {
        let chord = self.spec.tolerance.chord;
        for most in EVEN_MOVES {
            for times in FACET_STEPS {
                let limits = EvenLimits {
                    step: times * chord,
                    most: most * chord,
                };
                if let Some(even) = self.evened_below(limits, stay)? {
                    return Ok(Some(even));
                }
            }
        }
        Ok(None)
    }

    fn evened_below(self, limits: EvenLimits, stay: Stay) -> Result<Option<EvenBase>, Limit> {
        let s = self.solid;
        let EvenLimits { step, most } = limits;
        // the layer starts below the lowest place of a step, which takes a part of its depth
        if step > 0.1 * self.spec.depth {
            return Ok(None);
        }
        let steps: Table<Triangle, bool> = s.triangles().map(|t| self.is_step(t, step)).collect();
        if !steps.iter().any(|&is| is) {
            return Ok(None);
        }
        // a second set of face numbers for the triangles without a layer, which also keeps the
        // border between both in place
        let count = s.face_count();
        let mut faces = s.faces().clone();
        for g in s.faces().geometries.iter() {
            faces.add_geometry(g.clone());
        }
        let numbers = faces
            .of
            .numbered()
            .map(|(t, &f)| if self.kept[t] { f } else { f.later(count) })
            .collect();
        // what follows moves points off the surface, so nothing is promised about the facets
        faces = faces.with_numbers(numbers).with_chords(Chords::default());
        faces.names.clear();
        // the facets of other faces are no more than samples of them
        let stiff = match stay {
            Stay::Flat => faces.geometries.map(|x| {
                matches!(
                    x.surface(),
                    Surface::Flat { .. } | Surface::Cylinder { .. } | Surface::Cone { .. }
                )
            }),
            Stay::Loose => Table::new(),
        };
        let split = s.clone().with_faces(faces);
        let Some(made) = Draft::from(split).cleaned_beside(&steps, step, &stiff)? else {
            return Ok(None);
        };
        let made = made.solid;
        // a step may also go when narrow triangles turn, with as many as before
        if made.corners() == s.corners() {
            return Ok(None);
        }
        // the far side of the layer is off by no more than the surface has moved
        if !made.stays_near(&s.facets(), most)? || !s.stays_near(&made.facets(), most)? {
            return Ok(None);
        }
        let even = EvenBase {
            kept: made.face_numbers().map(|f| f.row() < count),
            solid: made,
            spec: LayerSpec {
                sunk: step,
                ..self.spec
            },
        };
        // with some steps gone and others not, a wall takes long, or comes out uneven beside them
        let layer = even.layer();
        let has_step = || layer.solid.triangles().any(|t| layer.is_step(t, step));
        Ok((stay == Stay::Loose || !has_step()).then_some(even))
    }

    /// Whether a triangle is narrower than `step` and stands off its neighbors like a step, away
    /// from all faces without a layer
    fn is_step(self, t: Triangle, step: f64) -> bool {
        let s = self.solid;
        let sides = t.sides();
        let longest = sides
            .iter()
            .fold(0.0, |most: f64, &h| most.max(s.side_length(h)));
        let stands = sides.iter().any(|&h| !s.is_smooth(h));
        if !stands || s.normal(t).len() > step * longest {
            return false;
        }
        let mut around = sides.into_iter().flat_map(|h| s.fan(h));
        around.all(|k| self.kept[k.triangle()])
    }
}
