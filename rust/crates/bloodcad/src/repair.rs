//! Loose triangles that become a solid, and dense solids that get fewer triangles

use std::fmt;

use bloodcad_kernel::{
    self as kernel, FewerOptions, InnerFacing, RepairError, RepairErrorKind, RepairOptions,
    ShapeErrorKind, SimplifyError, SimplifyErrorKind,
};
use bloodcad_units::{Angle, Area, Length, Quantity, Volume};

use crate::fault::{Fault, FaultCode, FaultPlace, InStep, Result, coded};
use crate::place::Plane;
use crate::point::Point3;
use crate::solid::Solid;

/// What a repair may change
///
/// The standard one joins points that are 0.001 mm apart and closes holes up to 10 mm wide, as long
/// as they leave no more than a hundredth of the volume open
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Repair(RepairOptions);

impl Repair {
    /// What a file needs whose surface is only cracked or turned around
    pub fn standard() -> Self {
        Self::default()
    }

    /// Points on open borders that are this close become one. At most 1 mm
    #[must_use]
    pub fn weld(self, distance: Length) -> Self {
        Self(RepairOptions {
            weld: distance.in_mm(),
            ..self.0
        })
    }

    /// Closes holes up to this wide. What stood on a missing face is lost without a trace, so allow
    /// no more than needed
    #[must_use]
    pub fn close_holes(self, width: Length) -> Self {
        Self(RepairOptions {
            largest_hole: width.in_mm(),
            ..self.0
        })
    }

    /// Cuts the part flat first and keeps what lies in front of the plane, so a scan loses its
    /// ragged bottom. The cut face is flat, however wide it is
    #[must_use]
    pub fn cut_at(self, plane: Plane) -> Self {
        Self(RepairOptions {
            cut: Some(plane.0),
            ..self.0
        })
    }

    /// Leaves out loose pieces that enclose less than this, such as dust of a scan
    #[must_use]
    pub fn drop_pieces(self, below: Volume) -> Self {
        Self(RepairOptions {
            smallest_piece: below.in_mm3(),
            ..self.0
        })
    }

    /// Goes on when the holes leave up to this share of the volume open, such as 0.05
    ///
    /// Then [`RepairReport::volume_doubt`] tells how much of the volume is a guess
    #[must_use]
    pub fn allow_doubt(self, share: f64) -> Self {
        Self(RepairOptions {
            largest_doubt: share,
            ..self.0
        })
    }

    pub(crate) fn of(self, mesh: &kernel::Mesh, step: &str) -> Result<Repaired> {
        let made = mesh.repair(&self.0).map_err(|e| of_repair(step, e))?;
        Ok(Repaired {
            solid: made.solid.into(),
            report: RepairReport::from(&made.report),
        })
    }
}

/// A repaired solid, and what was changed to get it
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Repaired {
    /// As sound as any other solid
    pub solid: Solid,
    /// What was changed
    pub report: RepairReport,
}

/// A hole that a repair closed
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct FilledHole {
    /// The middle of the hole
    pub center: Point3,
    /// The diagonal of the box around it
    pub width: Length,
    /// The area of the cover
    pub area: Area,
    /// An estimate of how much the volume differs between the covers that fit. Something that stood
    /// on the missing face leaves no trace, so zero is no proof
    pub volume_doubt: Volume,
}

/// A surface that a repair left out: a loose piece, or a flap or wall that hung on others
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct DroppedPiece {
    /// The middle of the piece
    pub center: Point3,
    /// What it encloses, or could enclose if it is open
    pub volume: Volume,
    /// How many triangles it had
    pub triangles: usize,
}

/// A closed surface inside of the material that the file does not give as a hollow. Its volume counts
/// as doubt
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct InnerSurface {
    /// The middle of the surface
    pub center: Point3,
    /// What it encloses
    pub volume: Volume,
    /// Whether it is a body, which is filled, or nothing tells
    pub facing: InnerFacing,
}

/// Everything that a repair changed. As text, it has a line for each change
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct RepairReport {
    /// Points that moved onto another one
    pub welded: usize,
    /// The farthest that one of them moved
    pub farthest_move: Length,
    /// Triangles that came twice or had no area
    pub removed: usize,
    /// Edges that were cut in two, because a point of the other side lies on them
    pub split_edges: usize,
    /// Triangles that were turned over
    pub flipped: usize,
    /// The area of the face that the cut left, if there was one
    pub cut: Option<Area>,
    /// The holes that were closed
    pub holes: Vec<FilledHole>,
    /// The pieces that were left out
    pub dropped: Vec<DroppedPiece>,
    /// Bodies that ran into each other and became one. Those that lie whole in another one are in
    /// `inner`
    pub joined: usize,
    /// Surfaces inside of the material that are filled, or that may be a hollow
    pub inner: Vec<InnerSurface>,
    /// How much of the volume is a guess, for all holes, flaps and inner surfaces together
    pub volume_doubt: Volume,
    is_unchanged: bool,
}

impl From<&kernel::RepairReport> for RepairReport {
    fn from(r: &kernel::RepairReport) -> Self {
        Self {
            welded: r.welded,
            farthest_move: Length::mm(r.farthest_move),
            removed: r.collapsed + r.copies,
            split_edges: r.split_edges,
            flipped: r.flipped,
            cut: r.cut.map(|c| Area::mm2(c.area)),
            holes: r
                .holes
                .iter()
                .map(|h| FilledHole {
                    center: h.center.into(),
                    width: Length::mm(h.width),
                    area: Area::mm2(h.area),
                    volume_doubt: Volume::mm3(h.volume_doubt),
                })
                .collect(),
            dropped: r
                .dropped
                .iter()
                .map(|p| DroppedPiece {
                    center: p.center.into(),
                    volume: Volume::mm3(p.volume),
                    triangles: p.triangles,
                })
                .collect(),
            joined: r.joined,
            inner: r
                .inner
                .iter()
                .map(|s| InnerSurface {
                    center: s.center.into(),
                    volume: Volume::mm3(s.volume),
                    facing: s.facing,
                })
                .collect(),
            volume_doubt: Volume::mm3(r.volume_doubt),
            is_unchanged: r.is_unchanged(),
        }
    }
}

impl RepairReport {
    /// Whether the triangles already were a sound solid
    pub fn is_unchanged(&self) -> bool {
        self.is_unchanged
    }
}

impl fmt::Display for RepairReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_unchanged {
            return f.write_str("nothing had to be repaired");
        }
        let mut lines = Vec::new();
        let mut count = |n: usize, one: &str, many: &str| {
            if n > 0 {
                lines.push(format!("{n} {}", if n == 1 { one } else { many }));
            }
        };
        let far = self.farthest_move;
        count(
            self.welded,
            &format!("point moved onto another one, {far:.6} away"),
            &format!("points moved onto others, at most {far:.6} away"),
        );
        count(
            self.removed,
            "triangle without area or that came twice is gone",
            "triangles without area or that came twice are gone",
        );
        count(
            self.split_edges,
            "edge was cut in two at a point of its neighbor",
            "edges were cut in two at points of their neighbors",
        );
        count(
            self.flipped,
            "triangle was turned over",
            "triangles were turned over",
        );
        count(
            self.joined,
            "body ran into another one and joined it",
            "bodies ran into others and joined them",
        );
        lines.extend(
            self.cut
                .map(|area| format!("the cut left a face of {area:.3}")),
        );
        lines.extend(self.holes.iter().map(|h| {
            let FilledHole {
                center,
                width,
                volume_doubt,
                ..
            } = h;
            format!(
                "a hole of {width:.3} near {} was closed, which leaves {volume_doubt:.3} open",
                near(*center)
            )
        }));
        lines.extend(self.dropped.iter().map(|p| {
            let DroppedPiece {
                center,
                volume,
                triangles,
            } = p;
            format!(
                "a piece of {triangles} triangles near {} with {volume:.3} was left out",
                near(*center)
            )
        }));
        lines.extend(self.inner.iter().map(|s| {
            let InnerSurface {
                center,
                volume,
                facing,
            } = s;
            let told = match facing {
                InnerFacing::Outward => {
                    "faces outward, so it is filled as a body, and it can be a hollow written inside out"
                },
                InnerFacing::Unclear => {
                    "has triangles that face both ways, so it can be a hollow or a body"
                }
            };
            format!("a surface around {volume:.3} near {} {told}", near(*center))
        }));
        if lines.is_empty() {
            lines.push("the surface was turned around".into());
        }
        f.write_str(&lines.join("\n"))
    }
}

/// A place in short, as digits below a micron say nothing here
fn near(p: Point3) -> String {
    format!("({:.3}, {:.3}, {:.3})", p.x, p.y, p.z)
}

fn placed(fault: Fault, place: Option<kernel::V3>) -> Fault {
    match place {
        Some(p) => fault.at(FaultPlace::Space(p.into())),
        None => fault,
    }
}

/// What helps with a surface that no repair can save
const ON_CELLS: &str = "build it anew from cells with `voxel_repaired`";

fn of_repair(step: &str, e: RepairError) -> Fault {
    use RepairErrorKind as Kind;
    let plain = |code: FaultCode| Fault::new(code, step, e.kind.to_string());
    let fault = match e.kind {
        Kind::BadNumber => plain(FaultCode::OutOfRange)
            .hint("weld points up to 1 mm apart, and use no limit below zero"),
        Kind::Empty => plain(FaultCode::EmptyFile).hint("export the shapes themselves"),
        Kind::Nothing => plain(FaultCode::NothingLeft)
            .hint("check that the triangles enclose something, and that the cut keeps it"),
        Kind::Missed => plain(FaultCode::Missed)
            .hint("move the plane into the part. What lies in front of it stays"),
        Kind::OneSided | Kind::BranchingEdge | Kind::Misfacing => {
            plain(FaultCode::OpenSurface).hint(ON_CELLS)
        }
        Kind::HoleTooWide { width, most } => Fault::new(
            FaultCode::OpenSurface,
            step,
            "a hole is wider than `close_holes` allows",
        )
        .at_least(Length::mm(most), Length::mm(width))
        .hint("allow that width if a cover is right there, or cut the part flat with `cut_at`"),
        Kind::HoleTooRagged { .. } => plain(FaultCode::OpenSurface)
            .hint("cut the part flat there with `cut_at`")
            .hint(ON_CELLS),
        Kind::CrossesItself => plain(FaultCode::Tangled).hint(ON_CELLS),
        Kind::UncertainVolume { share, most } => Fault::new(
            FaultCode::Undecided,
            step,
            "holes, flaps or surfaces inside the part leave more of the volume open than `allow_doubt` \
             says",
        )
        .at_least(Quantity::number(most), Quantity::number(share))
        .hint("allow that share if a guess is good enough, or cut the part flat with `cut_at`"),
        Kind::Shape(kind) => {
            let (code, hint) = coded(kind);
            hint.into_iter().fold(plain(code), Fault::hint)
        }
    };
    placed(fault, e.place)
}

/// How a dense solid gets fewer triangles
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fewer {
    within: Length,
    options: FewerOptions,
}

impl Fewer {
    /// The surface may move this far, from 0.0001 to 10 mm. Edges that turn by 30 degrees or more
    /// stay
    pub fn within(distance: Length) -> Self {
        Self {
            within: distance,
            options: FewerOptions::default(),
        }
    }

    /// Keeps edges that turn by this much or more, from 1 to 90 degrees
    #[must_use]
    pub fn keep_edges(self, from: Angle) -> Self {
        Self {
            options: FewerOptions {
                sharp: from.in_degrees(),
            },
            ..self
        }
    }
}

/// A solid with fewer triangles, and how far that moved its surface
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct FewerTriangles {
    /// The new solid. Checks know how far its faces may be off
    pub solid: Solid,
    /// How many triangles are gone
    pub removed: usize,
    /// No point of the new surface is farther than this from the old one, and the other way around.
    /// It is proven for every point, not measured at some
    pub farthest: Length,
}

impl Solid {
    /// The same solid with fewer triangles, for dense scans and solids from a grid
    ///
    /// Sharp edges and flat faces stay. Where a wall or a gap is thin, its surface moves by at most a
    /// quarter of that, so nothing vanishes or touches. For flat faces alone, without moving
    /// anything, there is [`Solid::simplified`]
    pub fn with_fewer_triangles(&self, how: Fewer) -> Result<FewerTriangles> {
        let made = self
            .0
            .with_fewer_triangles(how.within.in_mm(), &how.options);
        let made = made.map_err(|e| of_simplify(how.within, e))?;
        Ok(FewerTriangles {
            solid: made.solid.into(),
            removed: made.removed,
            farthest: Length::mm(made.farthest),
        })
    }

    /// The same solid without points and triangles that its flat faces do not need. Nothing moves
    pub fn simplified(&self) -> Result<Self> {
        self.0.simplified().step("simplify").map(Self::from)
    }
}

fn of_simplify(within: Length, e: SimplifyError) -> Fault {
    use SimplifyErrorKind as Kind;
    let plain = |code: FaultCode| Fault::new(code, "fewer triangles", e.kind.to_string());
    let fault = match e.kind {
        Kind::BadDistance => {
            let nearest = within
                .in_mm()
                .clamp(FewerOptions::LEAST_WITHIN, FewerOptions::MOST_WITHIN);
            plain(FaultCode::OutOfRange)
                .measured(within, Length::mm(nearest))
                .hint("use `simplified` to move nothing at all")
        }
        Kind::BadAngle => plain(FaultCode::BadAngle),
        Kind::Tangled => {
            plain(FaultCode::Tangled).hint("build it anew from cells with `voxel_offset` by 0 mm")
        }
        Kind::Unproven => plain(FaultCode::Undecided).hint("try another distance"),
        Kind::OverBudget(limit) => {
            let (code, hint) = coded(ShapeErrorKind::OverBudget(limit));
            hint.into_iter().fold(plain(code), Fault::hint)
        }
    };
    placed(fault, e.place)
}
