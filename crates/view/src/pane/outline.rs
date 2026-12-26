//! The edges of a part as lines of a view

use feruscad_kernel::V3;

use crate::ink::{Ink, Line, on_layer};
use crate::layer::Blade;
use crate::mesh::{Bend, Edge};
use crate::pane::{Frame, Surfaces};
use crate::part::{Look, Part};

impl Frame {
    /// Draws the edges of one part, whose points are at `seen` on the sample grid
    pub(super) fn outline(&self, p: &Part, seen: &[V3], surfaces: &Surfaces, ink: &mut Ink) {
        // a face seen edge-on counts as turned away
        let normals = p.mesh.normals.iter();
        let facing: Vec<bool> = normals.map(|n| n.dot(self.camera.toward) > 1e-7).collect();
        let turns = |[left, right]: [u32; 2]| facing[left as usize] != facing[right as usize];
        let Surfaces {
            solid,
            glass,
            blade,
            beside: slack,
            ..
        } = surfaces;
        let slack = *slack;
        let sliced = blade.as_ref().map(|blade| Sliced {
            blade,
            part: p,
            seen,
            facing: &facing,
        });
        let mut lines = Vec::new();
        for e in &p.mesh.edges {
            let line = match e.bend {
                // where the surface goes on through the plane, the edge is the rim of the cut
                _ if sliced.as_ref().is_some_and(|s| s.is_rim(e)) => Line::Outline,
                Bend::Smooth(beside) if !turns(beside) => continue,
                Bend::Sharp(beside) if !turns(beside) => Line::Crease,
                Bend::Smooth(_) | Bend::Sharp(_) => Line::Outline,
                Bend::Crowded => Line::Crease,
                Bend::Open => Line::Torn,
            };
            let ends = e.ends.map(|c| seen[c as usize]);
            let rest = match &sliced {
                Some(s) => s.rest(e),
                None => Some(ends),
            };
            lines.extend(rest.map(|ends| (ends, line)));
        }
        if let Some(blade) = blade {
            let rims = p.mesh.corners.iter().filter_map(|t| {
                let rim = blade.crossing(t.map(|c| seen[c as usize]))?;
                Some((rim, Line::Outline))
            });
            lines.extend(rims);
        }

        for (whole, line) in lines {
            let Some(ends) = on_layer(whole, solid.width, solid.height) else {
                continue;
            };
            match (line, &glass) {
                (Line::Torn, _) => ink.trace(&[], ends, line, slack),
                (_, Some(glass)) if p.look == Look::SeeThrough => {
                    ink.trace(&[solid], ends, Line::Faint, slack);
                    ink.trace(&[solid, glass], ends, line, slack);
                }
                _ => ink.trace(&[solid], ends, line, slack),
            }
        }
    }
}

/// A part with a plane that cuts it
struct Sliced<'a> {
    blade: &'a Blade,
    part: &'a Part,
    seen: &'a [V3],
    facing: &'a [bool],
}

impl Sliced<'_> {
    fn corners(&self, t: u32) -> [V3; 3] {
        self.part.mesh.corners[t as usize].map(|c| self.seen[c as usize])
    }

    fn is_in_plane(&self, e: &Edge) -> bool {
        e.ends
            .iter()
            .all(|&c| self.blade.holds(self.seen[c as usize]))
    }

    /// What a cut leaves of an edge
    fn rest(&self, e: &Edge) -> Option<[V3; 2]> {
        // an edge in the plane goes with a face that is gone, and stays with one that is left
        if let Bend::Smooth(beside) | Bend::Sharp(beside) = e.bend
            && self.is_in_plane(e)
            && !beside.iter().any(|&t| self.stays(t))
        {
            return None;
        }
        let [a, b] = e.ends.map(|c| self.seen[c as usize]);
        self.blade.keep(a, b)
    }

    /// Whether an edge in the plane has one triangle on each side of it
    fn is_rim(&self, e: &Edge) -> bool {
        let (Bend::Smooth(beside) | Bend::Sharp(beside)) = e.bend else {
            return false;
        };
        if !self.is_in_plane(e) {
            return false;
        }
        let [one, two] = beside.map(|t| self.reach(t));
        one.min(two) < -self.blade.slack && one.max(two) > self.blade.slack
    }

    /// How far a triangle goes past the plane, or below zero if it stays behind it
    fn reach(&self, t: u32) -> f64 {
        let past = self.corners(t).map(|p| self.blade.past(p));
        let farther = |far: f64, x: f64| if x.abs() > far.abs() { x } else { far };
        past.into_iter().fold(0.0, farther)
    }

    /// Whether a cut leaves any of a triangle that has a side in its plane
    fn stays(&self, t: u32) -> bool {
        let corners = self.corners(t);
        let behind = |p: &V3| self.blade.past(*p) < -self.blade.slack;
        let lies_in_plane = corners.iter().all(|&p| self.blade.holds(p));
        corners.iter().any(behind) || (lies_in_plane && self.facing[t as usize])
    }
}
