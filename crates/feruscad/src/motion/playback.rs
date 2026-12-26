//! What the 3D viewer can play of a design: the motions that it proves, and the order in which its parts go together

use feruscad_kernel::PartTrack;
use feruscad_view::{DriveUnit, Insertion, Mover, Track};

use super::order::AssemblyOrder;
use super::rule::{AnyMotion, MotionRule};
use super::sealed::Counted;
use crate::digest::{Digest, Digested, Digester};
use crate::piece::Piece;
use crate::require::Requirement;

/// The tracks for the requirements of a design, in their order. Requirements on one motion share a track
pub(crate) fn tracks_of(requirements: &[Requirement], pieces: &[Piece]) -> Vec<Track> {
    let mut motions: Vec<Digest> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut tracks = Vec::new();
    for asked in requirements {
        if let Some(rule) = asked.motion() {
            let same = same_motion(rule);
            if motions.contains(&same) {
                continue;
            }
            motions.push(same);
            tracks.extend(motion_track(rule, pieces, &mut names));
        } else if let Some(order) = asked.order() {
            tracks.push(order_track(order, pieces, &mut names));
        }
    }
    tracks
}

/// The numbers of the pieces of a part
fn pieces_of(part: &str, pieces: &[Piece]) -> Vec<usize> {
    let numbered = pieces.iter().enumerate();
    numbered
        .filter(|(_, piece)| piece.item.part().as_str() == part)
        .map(|(number, _)| number)
        .collect()
}

/// A name that no track has yet
fn free_name(name: String, taken: &mut Vec<String>) -> String {
    let again = (2..).map(|count| format!("{name} ({count})"));
    let free = std::iter::once(name.clone())
        .chain(again)
        .find(|own| !taken.contains(own))
        .unwrap_or(name);
    taken.push(free.clone());
    free
}

/// None for a motion in which only parts move that the design does not have
fn motion_track(rule: &MotionRule, pieces: &[Piece], names: &mut Vec<String>) -> Option<Track> {
    let motion = rule.motion();
    let (unit, range) = match motion {
        AnyMotion::Turns(m) => (DriveUnit::Degrees, m.range.map(Counted::count)),
        AnyMotion::Slides(m) => (DriveUnit::Millimeters, m.range.map(Counted::count)),
    };
    let mut moving = Vec::new();
    let mut movers = Vec::new();
    for own in motion.made().parts() {
        let stays = matches!(own.track, PartTrack::Moves(moves) if moves.is_empty());
        let parts = pieces_of(own.name, pieces);
        if !stays && !parts.is_empty() {
            moving.push(own.name);
            let track = own.track.clone();
            movers.push(Mover { parts, track });
        }
    }
    (!movers.is_empty()).then(|| Track::Motion {
        name: free_name(moving.join(" + "), names),
        unit,
        range,
        movers,
    })
}

fn order_track(order: &AssemblyOrder, pieces: &[Piece], names: &mut Vec<String>) -> Track {
    let step = |own: &super::order::InsertStep| Insertion {
        name: own.part_name().to_string(),
        parts: pieces_of(own.part_name().as_str(), pieces),
        toward: own.approach_direction().0,
        distance: own.distance().in_mm(),
    };
    Track::Assembly {
        name: free_name("Assembly order".into(), names),
        steps: order.steps().iter().map(step).collect(),
    }
}

/// The same for all that is asked of one motion: its range, and which parts go which way
fn same_motion(rule: &MotionRule) -> Digest {
    let motion = rule.motion();
    let mut d = Digester::default();
    let (unit, range) = match motion {
        AnyMotion::Turns(m) => ("turns", m.range.map(Counted::count)),
        AnyMotion::Slides(m) => ("slides", m.range.map(Counted::count)),
    };
    d.text(unit);
    range.into_iter().for_each(|end| d.number(end));
    for part in motion.made().parts() {
        d.text(part.name);
        part.track.digest_into(&mut d);
    }
    d.end()
}
