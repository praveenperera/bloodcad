//! Puts the objects of a 3MF file in place

use std::collections::HashMap;
use std::num::NonZeroU8;
use std::sync::Arc;

use feruscad_kernel::{Affine, Color, Place, ShapeError, ShapeErrorKind::OutOfReach};

use crate::colored::{ColoredMesh, ColoredTriangles};
use crate::error::{ImportError, ImportErrorKind};
use crate::mesh::MOST_TRIANGLES;
use crate::unit::check_place;

use super::model::{MOST_PLACED, Model, Object, Paint, Reference, Shape, Surface};
use super::names::{Label, Names, Role};
use super::{ThreeMf, ThreeMfPart};

/// Most components inside each other
const MOST_DEPTH: usize = 64;

/// The build while its objects are put in place
pub(super) struct Build<'a> {
    models: &'a HashMap<Arc<str>, Model>,
    names: &'a Names,
    out: ThreeMf,
    placed: usize,
    triangles: usize,
    /// The objects around the one being placed, by their files and numbers
    open: Vec<(&'a str, usize)>,
}

/// What the objects around a mesh say about it
#[derive(Clone, Copy)]
struct Around<'a> {
    place: Affine,
    /// Which object of the build it is
    object: usize,
    name: &'a str,
    slot: Option<NonZeroU8>,
}

/// The first name that says something
fn first_name<const N: usize>(names: [&str; N]) -> &str {
    names.into_iter().find(|n| !n.is_empty()).unwrap_or("")
}

impl<'a> Build<'a> {
    pub(super) fn new(models: &'a HashMap<Arc<str>, Model>, names: &'a Names) -> Self {
        Self {
            models,
            names,
            out: ThreeMf {
                parts: Vec::new(),
                skipped: 0,
            },
            placed: 0,
            triangles: 0,
            open: Vec::new(),
        }
    }

    /// Places the items of the first model, or every mesh as it is when there are none
    pub(super) fn place_all(mut self, start: &'a Arc<str>) -> Result<ThreeMf, ImportError> {
        let first = &self.models[start];
        let top = |object| Around {
            place: Affine::IDENTITY,
            object,
            name: "",
            slot: None,
        };
        for (i, item) in first.items.iter().enumerate() {
            self.place(item, top(i), start)?;
        }
        if first.items.is_empty() {
            let meshes = first.objects.iter().filter_map(|(n, o)| match &o.shape {
                Shape::Surface(s) => Some((*n, o, s)),
                Shape::Group(_) => None,
            });
            for (i, (number, object, surface)) in meshes.enumerate() {
                self.count()?;
                self.place_surface(first, number, object, surface, top(i))?;
            }
        }
        if self.out.parts.is_empty() {
            return Err(ImportErrorKind::Empty.into());
        }
        Ok(self.out)
    }

    fn count(&mut self) -> Result<(), ImportErrorKind> {
        self.placed += 1;
        if self.placed > MOST_PLACED {
            return Err(ImportErrorKind::TooMany { most: MOST_PLACED });
        }
        Ok(())
    }

    /// Places an object that `r` names in the file `from`
    fn place(
        &mut self,
        r: &'a Reference,
        around: Around<'a>,
        from: &str,
    ) -> Result<(), ImportError> {
        let fault = |kind: ImportErrorKind| kind.on_line(r.line).in_file(from);
        let own = (&*r.file, r.object);
        if self.open.contains(&own) {
            return Err(fault(ImportErrorKind::Cycle));
        }
        if self.open.len() == MOST_DEPTH {
            return Err(fault(ImportErrorKind::TooDeep { most: MOST_DEPTH }));
        }
        self.count().map_err(fault)?;
        let missing = || fault(ImportErrorKind::Missing);
        let model = self.models.get(&r.file).ok_or_else(missing)?;
        let object = model.object(r.object).ok_or_else(missing)?;
        let at = Around {
            place: r.place.then(around.place),
            ..around
        };
        check_place(at.place).map_err(fault)?;
        match &object.shape {
            Shape::Surface(surface) => {
                let placed = self.place_surface(model, r.object, object, surface, at);
                placed.map_err(|e| if e.place.is_none() { fault(e.kind) } else { e })
            }
            Shape::Group(all) => {
                let whole = self.label(r.object);
                let inner = Around {
                    name: first_name([&object.name, whole.map_or("", |l| &l.name), at.name]),
                    slot: whole.and_then(|l| l.slot).or(at.slot),
                    ..at
                };
                self.open.push(own);
                for c in all {
                    self.place(c, inner, &r.file)?;
                }
                self.open.pop();
                Ok(())
            }
        }
    }

    /// What the names say about an object, if the build places it
    fn label(&self, number: usize) -> Option<&'a Label> {
        let label = self.names.objects.get(&number);
        label.filter(|_| self.open.is_empty())
    }

    /// What the names say about a mesh in the object that the build places
    ///
    /// Slicers only name objects of the build. The same object inside another one is a part of that
    /// one, and what it is called or printed in by itself does not count there
    fn role(&self, number: usize) -> Option<&'a Role> {
        // a mesh that is placed by itself has its own number for both
        let object = self.open.first().map_or(number, |(_, n)| *n);
        self.names.parts.get(&(object, number))
    }

    fn place_surface(
        &mut self,
        model: &Model,
        number: usize,
        object: &Object,
        surface: &Surface,
        at: Around<'_>,
    ) -> Result<(), ImportError> {
        let whole = self.label(number);
        let role = self.role(number);
        let whole_slot = whole.and_then(|l| l.slot);
        let own_slot = role.and_then(|r| r.label.slot);
        // these slicers print a mesh that is placed by itself in the filament of the object, if it
        // names one. Inside another object only its own counts
        let slot = whole_slot.or(own_slot).or(at.slot);
        if !object.is_solid || role.is_some_and(|r| !r.is_solid) {
            self.out.skipped += 1;
            return Ok(());
        }
        self.triangles += surface.triangles.len();
        if self.triangles > MOST_TRIANGLES {
            let most = MOST_TRIANGLES;
            return Err(ImportErrorKind::TooMany { most }.into());
        }
        let Some((mesh, paint)) = placed(model, surface, at.place)? else {
            self.out.skipped += 1;
            return Ok(());
        };
        let name = first_name([
            &object.name,
            role.map_or("", |r| &r.label.name),
            whole.map_or("", |l| &l.name),
            at.name,
        ]);
        let material = paint.map(|p| p.name.as_str()).filter(|n| !n.is_empty());
        self.out.parts.push(ThreeMfPart {
            name: name.into(),
            object: at.object,
            color: paint.map(|p| p.color),
            material: material.map(str::to_owned),
            slot,
            mesh,
        });
        Ok(())
    }
}

/// The triangles of a surface at a place with the paint of its largest area, or nothing if it has
/// none
fn placed<'a>(
    model: &'a Model,
    surface: &Surface,
    at: Affine,
) -> Result<Option<(ColoredMesh, Option<&'a Paint>)>, ImportError> {
    let paints: Vec<_> = surface.paints.iter().map(|&p| model.paint(p)).collect();
    let mut areas = vec![0.0; paints.len()];
    let is_mirrored = at.mirrors();
    let mut out = ColoredTriangles::default();
    for t in &surface.triangles {
        // only triangles are limited over all placements, so a point without one must cost nothing
        let [a, b, c] = t.points.map(|i| at.point(surface.points[i as usize]));
        // asked before a triangle without area is left out, as numbers that are too large become the
        // same one
        if let Some(&far) = [a, b, c].iter().find(|p| !p.is_in_reach()) {
            let place = Some(Place::Space(far));
            return Err(ShapeError {
                kind: OutOfReach,
                place,
            }
            .into());
        }
        let turned = if is_mirrored { [a, c, b] } else { [a, b, c] };
        let row = t.paint.map(|p| p.row());
        let color = row.and_then(|r| paints[r]).map(|p| p.color);
        if out.push(turned, color)
            && let Some(row) = row
        {
            areas[row] += (b - a).cross(c - a).len();
        }
    }
    match out.finish() {
        Ok(mesh) => Ok(Some((mesh, largest(&paints, &areas)))),
        Err(e) if e.kind == ImportErrorKind::Empty => Ok(None),
        Err(e) => Err(e),
    }
}

/// The color of the largest area, with the name that most of it has
fn largest<'a>(paints: &[Option<&'a Paint>], areas: &[f64]) -> Option<&'a Paint> {
    // two entries may hold one color, and two of these may have one name
    let mut colors: HashMap<Color, f64> = HashMap::new();
    let mut names: HashMap<&Paint, f64> = HashMap::new();
    let found = || {
        paints
            .iter()
            .zip(areas)
            .filter_map(|(p, a)| Some(((*p)?, a)))
    };
    for (paint, area) in found() {
        *colors.entry(paint.color).or_default() += area;
        *names.entry(paint).or_default() += area;
    }
    let mut best = None;
    let mut most = (0.0, 0.0);
    for (paint, _) in found() {
        let share = (colors[&paint.color], names[paint]);
        if share > most {
            (most, best) = (share, Some(paint));
        }
    }
    best
}
