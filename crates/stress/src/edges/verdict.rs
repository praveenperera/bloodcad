//! What must hold for work on edges, against exact surfaces and without the kernel's own logic

use feruscad_check::{Limits, read_bytes};
use feruscad_kernel::{Affine, EdgeError, FileMesh, InspectErrorKind, Solid, V3};

use super::ball::Crotch;
use super::corners::{FlatEdge, flat_edges};
use super::family::{ASKS, CUT_POSTS, Edges, LEANING};
use super::feet::feet;
use super::leaning::{LeaningPost, farthest_off};
use super::lids::{DomedLid, add_ball};
use super::plain::Plain;
use super::posts::{SoftPost, mixed_posts};
use super::refusals::Asks;
use super::rolled::{CutPost, stands};
use super::slabs::slab_feet;
use super::{CaseError, EdgeCase, EdgeWork};

/// What the judge says about the cases of a seed
#[derive(Clone, Debug, Default)]
pub struct EdgeVerdict {
    /// How many results are right, also of sizes that a refusal named
    pub right: usize,
    /// How often there was no room, by the kernel's word
    pub refused: usize,
    /// What is wrong, with the name of the case
    pub wrong: Vec<String>,
    /// How many refusals named a size that works instead
    pub named: usize,
    /// How many places of exact rounds were looked for
    pub places: usize,
    /// The largest distance of one of them from its result, in mm
    pub off: f64,
}

/// How far a facet may lie off a round between flat faces: the chord of the usual tolerance, and
/// what cleaning moves
const CHORD: f64 = 0.0101;

/// The same where two rounds meet that both have facets, as one adds to the other
const CUT_OFF: f64 = 2.0 * CHORD;

/// What one result looks like beside the exact shape
#[derive(Clone, Debug, Default)]
struct Look {
    faults: Vec<String>,
    places: usize,
    off: f64,
}

/// The larger of two numbers, or none if one is none
pub(super) fn nan_max(a: f64, b: f64) -> f64 {
    if a > b || a.is_nan() { a } else { b }
}

impl Look {
    fn with(mut self, faults: Vec<String>) -> Self {
        self.faults.extend(faults);
        self
    }

    /// How far a result is from places of the exact surface
    fn at_places(made: &Solid, exact: &[V3], most: f64) -> Self {
        Self::off(farthest_off(made, exact), exact.len(), most)
    }

    fn off(off: f64, places: usize, most: f64) -> Self {
        // written so that a distance that is no number is a fault
        let faults = if off <= most {
            Vec::new()
        } else {
            vec![format!("{off} mm off the exact surface")]
        };
        Self {
            faults,
            places,
            off,
        }
    }
}

impl EdgeVerdict {
    /// Does the work of a case, and looks at the result
    fn judge(
        &mut self,
        case: &EdgeCase,
        look: impl FnOnce(&Solid) -> Result<Look, CaseError>,
    ) -> Result<(), CaseError> {
        self.count(&case.name, &case.solid, &case.made(), look)
    }

    fn count(
        &mut self,
        name: &str,
        before: &Solid,
        made: &Result<Solid, CaseError>,
        look: impl FnOnce(&Solid) -> Result<Look, CaseError>,
    ) -> Result<(), CaseError> {
        match made {
            Err(CaseError::Edge(EdgeError::NoRoom(_))) => self.refused += 1,
            Err(e) => self.wrong.push(format!("{name}: {e}")),
            Ok(m) => {
                let look = look(m)?;
                self.places += look.places;
                self.off = self.off.max(look.off);
                let faults = [torn(before, m), look.faults].concat();
                if faults.is_empty() {
                    self.right += 1;
                } else {
                    self.wrong.push(format!("{name}: {}", faults.join(", ")));
                }
            }
        }
        Ok(())
    }

    /// Judges the round on the rim of a lid
    pub fn lid(&mut self, lid: &DomedLid, radius: f64) -> Result<(), CaseError> {
        let exact = lid.exact_round(radius);
        self.judge(&lid.case(radius), |m| Ok(Look::at_places(m, &exact, 0.03)))
    }

    /// Judges a post whose rounds were made at once, and one after the other
    pub fn soft_post(&mut self, post: &SoftPost) -> Result<(), CaseError> {
        for (how, made) in post.results() {
            let made = made.clone().map_err(CaseError::Edge);
            self.count(&format!("{} {how}", post.name), &post.bare, &made, |m| {
                Ok(Look::default().with(post.faults(m)))
            })?;
        }
        Ok(())
    }

    /// Judges a round between two solids by the ball that rolls along both. Tells whether it was
    /// made
    fn on_balls(&mut self, crotch: &Crotch, radius: f64) -> Result<bool, CaseError> {
        let case = crotch.case(radius)?;
        let made = case.made();
        // a ball that comes back into its own round in a narrow crotch can also tangle the tool
        if matches!(made, Err(CaseError::Edge(EdgeError::Tangled))) {
            self.refused += 1;
            return Ok(false);
        }
        self.count(&case.name, &case.solid, &made, |m| {
            Ok(match crotch.beside_way(m, radius) {
                Some(b) => Look {
                    faults: b.fault().into_iter().collect(),
                    places: b.places,
                    off: b.off,
                },
                None => Look::default().with(vec!["has no exact way to compare with".into()]),
            })
        })?;
        Ok(made.is_ok())
    }

    /// Judges a refusal by what it names: a place on one of the edges, and a smaller size that works
    fn refusal(&mut self, case: &EdgeCase) -> Result<(), CaseError> {
        let made = case.made();
        // some of the edges lead outward and others inward, and no round goes on from one to the
        // other
        if matches!(made, Err(CaseError::Edge(EdgeError::BadEdge))) {
            self.refused += 1;
            return Ok(());
        }
        let exact = cross_sections(case);
        let Err(CaseError::Edge(EdgeError::NoRoom(room))) = &made else {
            return self.count(&case.name, &case.solid, &made, |m| {
                Ok(Look::at_places(m, &exact, CHORD))
            });
        };
        self.refused += 1;
        let mut wrong = |what: String| self.wrong.push(format!("{}: {what}", case.name));
        // in a corner several edges meet
        if let Err(e) = case.solid.edges_at(&[room.place])
            && e.kind != InspectErrorKind::Several
        {
            wrong(format!("refused at a place off the edges: {e}"));
        }
        let work = match case.work.instead(room.largest) {
            Ok(None) => return Ok(()),
            Err(what) => {
                wrong(what);
                return Ok(());
            }
            Ok(Some(work)) => work,
        };
        self.named += 1;
        let less = EdgeCase {
            name: format!("{}, instead {work:?}", case.name),
            work,
            ..case.clone()
        };
        let made = less.made();
        if let Err(e) = &made {
            self.wrong.push(format!("{} fails: {e}", less.name));
            return Ok(());
        }
        let exact = cross_sections(&less);
        self.count(&less.name, &less.solid, &made, |m| {
            Ok(Look::at_places(m, &exact, CHORD))
        })
    }
}

/// What is wrong with a solid whatever it should look like, when `before` had its work done
fn torn(before: &Solid, s: &Solid) -> Vec<String> {
    let mut out = Vec::new();
    if s.to_mesh().to_solid().is_err() {
        out.push("not closed".into());
    }
    let shape = |s: &Solid| (s.euler(), s.shell_count());
    if shape(s) != shape(before) {
        out.push(format!(
            "Euler and shells {:?} after {:?}",
            shape(s),
            shape(before)
        ));
    }
    if let Err(e) = s.topology() {
        out.push(format!("its faces are not known: {e}"));
    }
    if let Err(fault) = files_well(s) {
        out.push(fault);
    }
    out
}

/// Whether a file of the solid is clean to a reader that shares nothing with the kernel
pub(crate) fn files_well(s: &Solid) -> Result<(), String> {
    // 32-bit numbers are finest near zero
    let near = s
        .moved(Affine::shift(-s.bounds().center()))
        .map_err(|e| e.to_string())?;
    let bytes = FileMesh::new([&near]).map_err(|e| e.to_string())?.to_stl();
    let meshes = read_bytes(&bytes, "result.stl", &Limits::USUAL).map_err(|e| e.to_string())?;
    let [mesh] = meshes.as_slice() else {
        return Err(format!("{} meshes in a file", meshes.len()));
    };
    let r = mesh.mesh.report();
    if !r.is_clean() {
        return Err(mesh.mesh.explain(1));
    }
    let off = (r.sum - s.volume()).abs();
    if off > 1e-4 * s.volume() {
        return Err(format!("a file changes the volume by {off}"));
    }
    Ok(())
}

/// What the work leaves of an edge between flat faces
#[derive(Clone, Copy, Debug)]
enum Profile {
    /// A ball of this radius
    Round(f64),
    /// A flat this wide on the faces on the left and right
    Flat([f64; 2]),
}

impl Profile {
    fn size(self) -> f64 {
        match self {
            Self::Round(r) => r,
            Self::Flat([one, two]) => one.max(two),
        }
    }

    /// Places across the middle of an edge
    fn across(self, edge: &FlatEdge, out: &mut Vec<V3>) {
        let p = edge.middle();
        let [one, two] = edge.sides;
        match self {
            Self::Round(r) => {
                // the ball lies inside of an outward edge, and outside of an inward one
                let way = if edge.is_outward { 1.0 } else { -1.0 };
                let center = p - (one + two) * (way * r / (1.0 + one.dot(two)));
                add_ball(out, center, [one * way, two * way], r);
            }
            Self::Flat(sizes) => {
                let along = (edge.ends[1] - edge.ends[0]).unit();
                // on each face away from the edge, which goes counterclockwise around the first
                let [a, b] = [
                    p + one.cross(along) * sizes[0],
                    p - two.cross(along) * sizes[1],
                ];
                out.extend((0..=8).map(|i| a + (b - a) * (f64::from(i) / 8.0)));
            }
        }
    }
}

/// How far a place may lie off the edge that it picks
const PICKS: f64 = 1e-6;

/// What a case leaves of one of the edges, or `None` for an edge without work and for work that
/// changes along the edge
fn profile(case: &EdgeCase, edge: &FlatEdge) -> Option<Profile> {
    let middle = edge.middle();
    let i = case
        .places
        .iter()
        .position(|p| p.distance_to(middle) < PICKS)?;
    Some(match &case.work {
        EdgeWork::Round(r) => Profile::Round(*r),
        EdgeWork::Each(radii) => Profile::Round(radii[i]),
        EdgeWork::Flat(size) => Profile::Flat([*size; 2]),
        EdgeWork::Uneven { on, across, face } => {
            let is_first = (*face - middle).dot(edge.sides[0]).abs() < PICKS;
            Profile::Flat(if is_first {
                [*on, *across]
            } else {
                [*across, *on]
            })
        }
        EdgeWork::Varying(_) => return None,
    })
}

/// Places on the exact rounds and flats between flat faces, in the middle of each edge that no
/// other work comes near
fn cross_sections(case: &EdgeCase) -> Vec<V3> {
    let edges = flat_edges(&case.solid);
    let works: Vec<Option<Profile>> = edges.iter().map(|e| profile(case, e)).collect();
    let mut out = Vec::new();
    for (i, (edge, work)) in edges.iter().zip(&works).enumerate() {
        let Some(work) = work else { continue };
        let is_alone = edges
            .iter()
            .zip(&works)
            .enumerate()
            .all(|(j, (other, near))| {
                // faces that meet at half a right angle put the end of a round 2.4 radii away
                let theirs = near.map_or(0.0, Profile::size);
                j == i || other.distance_to(edge.middle()) > 2.5 * work.size().max(theirs)
            });
        if is_alone {
            work.across(edge, &mut out);
        }
    }
    out
}

impl Edges {
    /// Makes the cases of a seed and judges them
    pub fn judge(self, seed: u64) -> Result<EdgeVerdict, CaseError> {
        let mut v = EdgeVerdict::default();
        match self {
            Self::Arms(_, arms) => {
                for arm in arms.row(seed)? {
                    for &r in &arm.radii {
                        if !v.on_balls(&arm.crotch, r)? {
                            break;
                        }
                    }
                }
            }
            Self::CutPosts => {
                for post in CutPost::row(seed, CUT_POSTS) {
                    v.judge(&post.case()?, |m| {
                        let off = post.places_off(m);
                        let most = off.iter().map(|x| x.1).fold(0.0, nan_max);
                        Ok(Look::off(most, off.len(), CUT_OFF))
                    })?;
                }
            }
            Self::Stands => {
                for (foot, radius) in stands(seed)? {
                    if !v.on_balls(&foot, radius)? {
                        for what in foot.room_faults(radius)? {
                            v.wrong
                                .push(format!("{} radius {radius}: {what}", foot.name));
                        }
                    }
                }
            }
            Self::Corners(_, c) => {
                for case in c.cases(seed)? {
                    let exact = cross_sections(&case);
                    v.judge(&case, |m| Ok(Look::at_places(m, &exact, CHORD)))?;
                }
            }
            Self::Feet(_, work, lean) => {
                for foot in feet(seed, work, lean)? {
                    let exact = cross_sections(&foot.case);
                    v.judge(&foot.case, |m| {
                        Ok(Look::at_places(m, &exact, CHORD).with(foot.faults(m)?))
                    })?;
                }
            }
            Self::Leaning(_, tilt) => {
                for post in LeaningPost::row(seed, LEANING, tilt) {
                    let exact = post.exact_foot();
                    v.judge(&post.case()?, |m| Ok(Look::at_places(m, &exact, 0.02)))?;
                }
            }
            Self::Plain(_, edge) => {
                for plain in Plain::row(seed, edge)? {
                    v.judge(&plain.case, |m| {
                        let (off, places) = plain.off(m);
                        Ok(Look::off(off, places, 0.0105))
                    })?;
                }
            }
            Self::Slab(_, other, is_flat) => {
                for foot in slab_feet(seed, other, is_flat)? {
                    let made = foot.case.made();
                    let is_refused = matches!(made, Err(CaseError::Edge(EdgeError::NoRoom(_))));
                    if is_refused && foot.has_room() {
                        let name = &foot.case.name;
                        v.wrong.push(format!("{name}: refused, though it has room"));
                    }
                    let exact = cross_sections(&foot.case);
                    v.count(&foot.case.name, &foot.case.solid, &made, |m| {
                        Ok(Look::at_places(m, &exact, CHORD).with(foot.faults(m)?))
                    })?;
                }
            }
            Self::Lids => {
                let lid = DomedLid::new(seed as f64)?;
                for r in lid.radii() {
                    v.lid(&lid, r)?;
                }
            }
            Self::Posts => {
                for post in mixed_posts(seed)? {
                    v.soft_post(&post)?;
                }
            }
            Self::Refusals(_, shape) => {
                for case in Asks::new(shape, seed).take(ASKS) {
                    v.refusal(&case?)?;
                }
            }
        }
        Ok(v)
    }
}
