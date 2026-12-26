//! Builds what a layer is for, and proves it

use crate::boolean::{Look, Operation, Take, Task, combine_marked};
use crate::budget::Limit;
use crate::error::ShapeErrorKind::{Nothing, Tangled};
use crate::ids::Table;
use crate::offset::error::{GridWall, OffsetError};
use crate::offset::even::{EvenBase, Stay};
use crate::offset::layer::{Layer, LayerEffort, LayerSide, LayerSpec, PlateEnds, is_apart};
use crate::shells::grid::wall_grid;
use crate::solid::{Draft, Shell, Solid};
use crate::tolerance::SPECK;

/// Pieces with more triangles than this can take a minute or more to join, and those with fewer
/// took 15 s at most
const MOST_IN_PIECES: usize = 300_000;

/// Few triangles are fast in any case, also for all overlaps in turn
const FEW_IN_PIECES: usize = 20_000;

/// The overlaps to try in turn, as factors of the usual one
const LAPS: [f64; 4] = [1.0, 0.6, 1.4, 0.8];

/// What becomes of a layer and the solid under it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayerUse {
    /// The part of the solid that the layer covers
    Wall,
    /// The layer without the solid
    Around,
    /// Both together
    Grown,
    /// The solid without the layer
    Shrunk,
    /// The layer alone
    Plate,
    /// The layer alone, for another Boolean whose result is measured. It may come out of the solid
    Tool,
}

/// A proven result
struct Tidied {
    solid: Solid,
    /// Whether a file can hold it
    for_file: bool,
}

/// How the last attempt went, which tells whether another one is worth its time
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LayerPace {
    /// It is over soon in any case
    Quick,
    /// The pieces were joined in the end, but it took long
    Slow,
    /// It was given up, as joining the pieces takes too long
    GivenUp,
}

/// Which surface the pieces of a layer start from
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LayerStart {
    /// Without tiny steps, as far as they can go while all flat facets stay flat
    Even,
    /// The true surface
    True,
    /// Without any tiny steps, where the ends of ridges may move aside by up to the tolerance
    Loose,
}

/// The surface that the pieces of a layer start from
enum Base<'a> {
    Even(Box<EvenBase>),
    True(Layer<'a>),
}

impl Base<'_> {
    fn layer(&self) -> Layer<'_> {
        match self {
            Self::Even(even) => even.layer(),
            Self::True(layer) => *layer,
        }
    }
}

impl LayerUse {
    /// Whether the result is a layer that stands on its faces alone, so that other faces do not
    /// trim it
    pub(super) fn is_alone(self) -> bool {
        matches!(self, Self::Plate | Self::Tool)
    }

    /// The call that does the same on a grid. There is none for a plate
    fn on_grid(self, l: Layer<'_>) -> Option<GridWall> {
        let depth = l.spec.depth;
        let whole = l.kept.iter().all(|&k| k);
        let instead = match self {
            Self::Wall if whole => GridWall::Hollow(depth),
            Self::Wall => GridWall::Shell(depth),
            Self::Around => GridWall::ShellAround(depth),
            Self::Grown => GridWall::Offset(depth),
            Self::Shrunk => GridWall::Offset(-depth),
            Self::Plate | Self::Tool => return None,
        };
        let out = l.spec.height().max(0.0);
        let has_grid = wall_grid(l.solid.bounds().grown(out), depth, None).is_ok();
        Some(if has_grid { instead } else { GridWall::Thicker })
    }
}

impl LayerSpec {
    /// The most triangles that a round of joins may leave
    ///
    /// Where all goes well there are about as many after each round as before, at most a tenth
    /// more. Pieces that cut through each other everywhere get three times as many in two rounds,
    /// and take minutes
    fn most_joined(self, sum: usize) -> Result<usize, OffsetError> {
        match self.effort {
            LayerEffort::Any => Ok(usize::MAX),
            LayerEffort::Limited if sum > MOST_IN_PIECES => Err(self.refusal()),
            LayerEffort::Limited => Ok(2 * sum.max(FEW_IN_PIECES)),
        }
    }
}

fn count_triangles(solids: &[Solid]) -> usize {
    solids.iter().map(Solid::triangle_count).sum()
}

impl<'a> Layer<'a> {
    /// Builds the result, proves it, and tries again with another overlap when a Boolean leaves a
    /// fold
    ///
    /// How far the pieces of a layer reach into each other does not show in the result, but it
    /// decides which nearly equal places the Booleans have to tell apart
    pub(super) fn made_into(self, what: LayerUse) -> Result<Solid, OffsetError> {
        let ends = match what {
            // what comes out of the solid goes away with the hollow
            LayerUse::Wall | LayerUse::Shrunk => PlateEnds::Past,
            _ => self.spec.ends,
        };
        let instead = what.on_grid(self);
        let l = Self {
            spec: LayerSpec {
                instead,
                ends,
                ..self.spec
            },
            ..self
        };
        l.made_from_any(what).map_err(|e| {
            if is_apart(e) {
                l.spec.refusal_or(crate::offset::WallTrouble::Apart, e)
            } else {
                e
            }
        })
    }

    fn with_lap(self, lap: f64) -> Self {
        Self {
            spec: self.spec.with_lap(lap),
            ..self
        }
    }

    fn base(self, start: LayerStart) -> Result<Option<Base<'a>>, Limit> {
        let even = |base| Base::Even(Box::new(base));
        Ok(match start {
            LayerStart::Even => self.evened(Stay::Flat)?.map(even),
            LayerStart::True => Some(Base::True(self)),
            LayerStart::Loose => self.evened(Stay::Loose)?.map(even),
        })
    }

    /// Starts from one surface after the other, until a file can hold the result
    fn made_from_any(self, what: LayerUse) -> Result<Solid, OffsetError> {
        // without tiny steps there is much less to join. The proof looks at the true surface, so
        // where it fails, the layer starts there as well
        let mut pace = LayerPace::Quick;
        let mut whole = None;
        let mut trouble = None;
        // quick joins first. Those with full care find a wall now and then where the quick ones do
        // not
        for take in [Take::First, Take::Best] {
            if take == Take::Best && pace == LayerPace::GivenUp {
                break;
            }
            for start in [LayerStart::Even, LayerStart::True, LayerStart::Loose] {
                let is_true = start == LayerStart::True;
                // the true surface has more to join than one without steps, and would take even
                // longer
                if is_true && pace == LayerPace::GivenUp || !is_true && what.is_alone() {
                    continue;
                }
                let Some(base) = self.base(start)? else {
                    continue;
                };
                match self.made_over(base.layer(), what, take, &mut pace) {
                    Ok(made) if made.for_file => return Ok(made.solid),
                    Ok(made) => {
                        if whole.is_none() || is_true {
                            whole = Some(made.solid);
                        }
                    }
                    Err(e) => {
                        if trouble.is_none() || is_true {
                            trouble = Some(e);
                        }
                    }
                }
            }
        }
        whole.ok_or_else(|| trouble.unwrap_or_else(|| self.spec.refusal()))
    }

    /// Tries one overlap after the other, with the pieces of the layer `base`
    fn made_over(
        self,
        base: Layer<'_>,
        what: LayerUse,
        take: Take,
        pace: &mut LayerPace,
    ) -> Result<Tidied, OffsetError> {
        // whole, but no file can hold it. That is still right for one that touches itself along an
        // edge
        let mut whole = None;
        for lap in LAPS {
            let attempt = self
                .with_lap(lap)
                .made_once(base.with_lap(lap), what, take, pace);
            let is_quick = *pace == LayerPace::Quick;
            let made = match attempt {
                Err(e) if e.is_tangled() && is_quick => continue,
                Err(e) if e.is_tangled() => return Err(self.spec.refusal()),
                made => made?,
            };
            if made.for_file || !is_quick {
                return Ok(made);
            }
            whole.get_or_insert(made);
        }
        whole.ok_or_else(|| OffsetError::Shape(Tangled.into()))
    }

    /// One attempt
    fn made_once(
        self,
        base: Layer<'_>,
        what: LayerUse,
        take: Take,
        pace: &mut LayerPace,
    ) -> Result<Tidied, OffsetError> {
        // only the result has to be free of folds, not the part of the layer that goes away
        let pieces = base.pieces()?;
        let sum = count_triangles(&pieces);
        let spec = self.spec;
        let is_slow = spec.effort == LayerEffort::Limited && sum > FEW_IN_PIECES;
        *pace = if is_slow {
            LayerPace::GivenUp
        } else {
            LayerPace::Quick
        };
        let layer =
            joined_parts(pieces, spec.most_joined(sum)?, take)?.ok_or_else(|| spec.refusal())?;
        if is_slow {
            *pace = LayerPace::Slow;
        }
        let s = self.solid;
        match what {
            LayerUse::Plate => {
                let made = added_up(layer)?.settled()?;
                self.stays(&made)?;
                self.tidied(self.full_to_faces(made)?)
            }
            LayerUse::Tool => self.tidied(added_up(layer)?.settled()?),
            LayerUse::Around => {
                let made = self.without_crumbs(added_up(layer)?.cut(s)?);
                self.stays(&made)?;
                self.tidied(made)
            }
            LayerUse::Wall => {
                // the hollow shows whether the wall has its thickness everywhere
                let room = self.without_crumbs(without_parts(s, &layer)?);
                self.holds(&room)?;
                self.tidied(s.cut(&room)?)
            }
            LayerUse::Grown => {
                let mut made = s.clone();
                for part in &layer {
                    made = made.union(part)?;
                }
                let made = self.without_crumbs(made);
                self.holds(&made)?;
                self.tidied(made)
            }
            LayerUse::Shrunk => {
                let made = self.without_crumbs(without_parts(s, &layer)?);
                self.holds(&made)?;
                self.tidied(made)
            }
        }
    }

    /// A plate inside a part, with what is missing between its straight ends and a face that bends
    /// away there
    fn full_to_faces(self, made: Solid) -> Result<Solid, OffsetError> {
        if self.spec.side == LayerSide::Outside || !self.plan().is_bent {
            return Ok(made);
        }
        let in_line = Self {
            spec: LayerSpec {
                ends: PlateEnds::InLine,
                ..self.spec
            },
            ..self
        };
        let wide = joined_parts(in_line.pieces()?, MOST_IN_PIECES, Take::Best)?
            .ok_or(OffsetError::TooLarge)?;
        Ok(made.union(&added_up(wide)?.intersect(self.solid)?)?)
    }

    /// Proves the result. Where a narrow triangle folds over once a file has rounded it, the result
    /// is cleaned with a coarser speck, which is still far below the tolerance
    fn tidied(self, made: Solid) -> Result<Tidied, OffsetError> {
        let mut whole = None;
        for times in [1.0, 4.0, 16.0, 64.0] {
            let speck = times * SPECK;
            let clean = if times == 1.0 {
                // a Boolean has already cleaned it once
                Some(made.clone())
            } else if speck > 0.3 * self.spec.tolerance.chord {
                None
            } else {
                let all = Table::filled(made.triangle_count(), true);
                Draft::from(made.clone())
                    .cleaned(&all, speck)?
                    .map(|c| c.solid)
            };
            let Some(clean) = clean else {
                break;
            };
            let solid = match clean.proven() {
                Ok(solid) => solid,
                Err(e) if e.kind == Tangled => continue,
                Err(e) => return Err(e.into()),
            };
            if solid.keeps_every_triangle_in_file() {
                return Ok(Tidied {
                    solid,
                    for_file: true,
                });
            }
            whole.get_or_insert(solid);
        }
        let solid = whole.ok_or(OffsetError::Shape(Tangled.into()))?;
        Ok(Tidied {
            solid,
            for_file: false,
        })
    }

    /// The result without hair-thin crumbs, which two pieces of the layer left between them or at
    /// its far side
    ///
    /// A crumb is thinner everywhere than the tolerance and the facets beside it explain, and no
    /// part or hollow of the solid was that thin there. As a loose part or a bubble in a wall it
    /// cannot be printed. Where nothing thicker is left, the result stays as it is
    fn without_crumbs(self, made: Solid) -> Solid {
        let shells = made.shells();
        if shells.count <= 1 {
            return made;
        }
        let reach = self.spec.depth + self.slack();
        let before = self.solid.shell_parts(&self.solid.shells());
        let is_crumb: Table<Shell, bool> = made
            .shell_parts(&shells)
            .iter()
            .map(|part| {
                let own = part.bounds();
                // half of what may be missing on both sides, as a crumb lies between two faces
                let most = 0.5 * self.spec.tolerance.chord + self.sag_near(own.grown(reach)) + 1e-3;
                let was_thin = |b: &Solid| b.bounds().grown(reach).holds(own) && b.is_thin(most);
                part.is_thin(most) && !before.iter().any(was_thin)
            })
            .collect();
        let crumbs = is_crumb.iter().filter(|&&is| is).count();
        if crumbs == 0 || crumbs == is_crumb.len() {
            return made;
        }
        made.without(&shells.of.map(|&n| is_crumb[n]))
    }
}

/// Joins the pieces of a layer into as few parts as possible, most often one
///
/// Where two of them touch at a hair's breadth, a Boolean may refuse to join them. They stay apart
/// then. Gives none as soon as a round of joins leaves more than `most` triangles
fn joined_parts(
    mut row: Vec<Solid>,
    most: usize,
    take: Take,
) -> Result<Option<Vec<Solid>>, OffsetError> {
    let task = Task {
        op: Operation::Union,
        look: Look::Changed,
        take,
    };
    // a second try starts at the second one, so that each meets its other neighbor
    let mut start = 0;
    while row.len() > 1 {
        let count = row.len();
        let mut rest = row.into_iter();
        let mut next: Vec<Solid> = rest.by_ref().take(start).collect();
        let mut sum = count_triangles(&next);
        while let Some(first) = rest.next() {
            let before = next.len();
            match rest.next() {
                None => next.push(first),
                Some(second) => match combine_marked(&first, &second, task) {
                    Ok(made) => next.push(made.solid),
                    Err(e) if e.kind == Tangled => next.extend([first, second]),
                    Err(e) => return Err(e.into()),
                },
            }
            sum += count_triangles(&next[before..]);
            if sum > most {
                return Ok(None);
            }
        }
        let is_joined = next.len() < count;
        row = next;
        if is_joined {
            start = 0;
        } else if start == 1 {
            break;
        } else {
            start = 1;
        }
    }
    // the pieces of one wall are one face
    Ok(Some(
        row.iter().map(Solid::with_flush_faces_joined).collect(),
    ))
}

/// The parts as one solid
fn added_up(parts: Vec<Solid>) -> Result<Solid, OffsetError> {
    let mut rest = parts.into_iter();
    let first = rest.next().ok_or(OffsetError::NoFaces)?;
    Ok(rest.try_fold(first, |sum, part| sum.union(&part))?)
}

/// The solid without any of the parts. The proof comes later
fn without_parts(s: &Solid, parts: &[Solid]) -> Result<Solid, OffsetError> {
    let mut left = s.clone();
    for part in parts {
        left = left.cut(part).map_err(|e| match e.kind {
            Nothing => OffsetError::TooLarge,
            _ => e.into(),
        })?;
    }
    Ok(left)
}

#[cfg(test)]
mod tests {
    use super::{LayerPace, LayerUse, Take, count_triangles, joined_parts};
    use crate::affine::Affine;
    use crate::offset::error::GridWall;
    use crate::offset::layer::{Layer, LayerSide, LayerSpec};
    use crate::offset::tests::handles::{handle_fineness, waisted_handle};
    use crate::primitive::{BoxPosition, block};
    use crate::tolerance::Tolerance;
    use crate::vector::{ORIGIN, v3};

    #[test]
    fn a_refusal_names_no_grid_where_none_is_fine_enough() {
        let instead = |size: f64, side, depth, what: LayerUse| {
            let part = block(v3(size, size, size), BoxPosition::Corner(ORIGIN)).unwrap();
            let kept = part.all_kept();
            let spec = LayerSpec::new(side, depth, Tolerance::STANDARD).unwrap();
            what.on_grid(Layer::new(&part, &kept, spec).unwrap())
        };
        let inside = |depth| instead(250.0, LayerSide::Inside, depth, LayerUse::Wall);
        assert_eq!(inside(0.4), Some(GridWall::Thicker));
        assert_eq!(inside(2.0), Some(GridWall::Hollow(2.0)));
        // two of the smallest cells are 0.02 mm
        let around = |depth| instead(2.0, LayerSide::Outside, depth, LayerUse::Around);
        assert_eq!(around(0.019), Some(GridWall::Thicker));
        assert_eq!(around(0.021), Some(GridWall::ShellAround(0.021)));
        // nothing else makes a plate
        assert_eq!(instead(2.0, LayerSide::Outside, 0.5, LayerUse::Plate), None);
    }

    #[test]
    fn bars_through_each_other_get_more_triangles_with_each_round_of_joins() {
        let bar = block(v3(20.0, 1.0, 1.0), BoxPosition::Center(ORIGIN)).unwrap();
        let bars: Vec<_> = [0.0, 45.0, 90.0, 135.0]
            .map(|turn| bar.moved(Affine::turn_z(turn)).unwrap())
            .into();
        let joined = |most| joined_parts(bars.clone(), most, Take::First).unwrap();
        let made = joined(200).unwrap();
        assert!(count_triangles(&made) > 48, "{}", count_triangles(&made));
        assert!(joined(48).is_none());
    }

    #[test]
    fn a_handle_shrinks_the_same_with_its_tiny_steps_and_without_them() {
        let t = handle_fineness();
        let s = waisted_handle(t);
        let made = s.offset(-3.0, t).unwrap();
        assert!(made.keeps_every_triangle_in_file() && made.shell_count() == 1);
        assert_eq!(made.self_crossing(), Ok(None));
        let kept = s.all_kept();
        let spec = LayerSpec::new(LayerSide::Inside, 3.0, t).unwrap();
        let l = Layer::new(&s, &kept, spec).unwrap();
        let mut pace = LayerPace::Quick;
        let slow = l
            .made_over(l, LayerUse::Shrunk, Take::Best, &mut pace)
            .unwrap()
            .solid;
        let slack = 1e-4 * slow.area();
        assert!((made.volume() - slow.volume()).abs() < slack);
        assert!((made.area() - slow.area()).abs() < slack);
    }
}
