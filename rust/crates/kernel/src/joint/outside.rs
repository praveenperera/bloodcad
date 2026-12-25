//! Ways in that start outside of all that is there

use std::sync::Arc;

use super::shape::slide_in;
use super::{Joint, JointTravel};
use crate::motion::PartMove;
use crate::placement::Placement;
use crate::plane::Direction;
use crate::solid::Solid;

/// How far apart parts start on such a way, in mm
const APART: f64 = 1.0;

/// How far the places of a solid go along a direction, from the least to the most
fn reach(solid: &Solid, place: Placement, along: Direction) -> [f64; 2] {
    let nothing = [f64::INFINITY, f64::NEG_INFINITY];
    solid.points().iter().fold(nothing, |[low, high], &p| {
        let at = place.point(p).dot(along.vector());
        [low.min(at), high.max(at)]
    })
}

impl JointTravel {
    /// Which way it goes, unless it only turns
    fn heading(&self) -> Option<Direction> {
        self.moves.iter().find_map(|m| match *m {
            PartMove::Slide { along, ratio } if ratio * (self.to - self.from) < 0.0 => {
                Some(along.reversed())
            }
            PartMove::Slide { along, .. } => Some(along),
            PartMove::Turn { .. } => None,
        })
    }

    /// The steps that take the part there from outside: this one alone, if all of what moves is
    /// behind all of what stays when it starts, or else also a straight one before it
    ///
    /// A part that starts in a closed room was never put there. From behind everything it can go
    /// anywhere, so such a way is one from outside
    fn starting_outside(self, moving: &[&Solid], still: &[(&Solid, Placement)]) -> Vec<Self> {
        let Some(along) = self.heading() else {
            return vec![self];
        };
        let start = self.at(self.from);
        let ahead = moving.iter().map(|s| reach(s, start, along)[1]);
        let behind = still.iter().map(|&(s, there)| reach(s, there, along)[0]);
        let over = ahead.fold(f64::NEG_INFINITY, f64::max) - behind.fold(f64::INFINITY, f64::min);
        if over <= 0.0 {
            return vec![self];
        }
        let far = over + APART;
        match self.moves[..] {
            // one longer slide is the same as two
            [PartMove::Slide { ratio: 1.0, .. }] => {
                let Self { from, to, .. } = self;
                vec![self.with_range(from - far, to)]
            }
            _ => vec![slide_in(start, along, far), self],
        }
    }
}

impl Joint {
    /// The same joint with ways in that start outside, also with your own parts on it. Halves that
    /// print together need none
    pub(super) fn starting_outside(mut self) -> Self {
        let forced = self.gives.forced();
        let still: Vec<(&Solid, Placement)> = [&self.first, self.pulled()]
            .into_iter()
            .chain(forced.map(|f| &f.first))
            .map(|s| (&**s, Placement::STILL))
            .collect();
        let moving: Vec<&Solid> = [&self.second]
            .into_iter()
            .chain(forced.map(|f| &f.second))
            .map(Arc::as_ref)
            .collect();
        // the halves are only apart before the first step
        let first = self.way_in.first().cloned();
        let first = first.map(|t| t.starting_outside(&moving, &still));
        // the third part goes in between both halves
        let both = [
            (&*self.first, Placement::STILL),
            (&*self.second, self.place),
        ];
        let last = self.extra.as_ref().and_then(|e| {
            // each third part goes in by one slide, which only gets longer
            let steps = e
                .way_in
                .clone()?
                .starting_outside(&[&e.solid, e.on_way()], &both);
            steps.into_iter().next()
        });
        if let Some(first) = first {
            self.way_in.splice(..1, first);
        }
        if let Some(e) = &mut self.extra {
            e.way_in = last;
        }
        self
    }
}
