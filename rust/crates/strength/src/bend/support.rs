//! What a part presses on, and where it lifts off
//!
//! A support pushes where the part moves into it, and never pulls. The movement that settles is the
//! one of least energy, and that energy is a bowl without a second low point. Each step solves for
//! the spots that press now and goes along that way down to its lowest point, so no step goes up and
//! the search cannot run in circles

use bloodcad_kernel::V3;

use crate::bend::equations::Factor;
use crate::bend::space::Space;
use crate::bend::stage::{Trouble, weights};
use crate::bend::touch::Dot;

/// How many steps down it takes at most
const STEPS: usize = 40;

/// How much force may be left at spots that lift off and yet pull, or press and are not stopped, as
/// a share of the load
const LEFT: f64 = 1e-7;

/// A spot of a support, and whether the part presses on it
pub(crate) type Pressed = (V3, bool);

/// The spots where a part may press
pub(crate) struct Support<'a> {
    pub(crate) space: &'a Space,
    pub(crate) dots: &'a [Dot],
    /// How hard each one pushes back for each mm
    pub(crate) hard: Vec<f64>,
    pub(crate) load: &'a [f64],
    /// All forces together
    pub(crate) force: f64,
}

/// A movement, the forces of the part alone against it, and how far each spot moves into the support
struct State {
    moves: Vec<f64>,
    own: Vec<f64>,
    into: Vec<f64>,
}

impl Support<'_> {
    /// The movement when just some spots press, and are fixed to the support
    fn solve(&self, factor: &Factor, presses: &[bool]) -> State {
        let mut moves = self.load.to_vec();
        factor.solve(&mut moves, 1);
        let into: Vec<f64> = self.dots.iter().map(|d| self.into(d, &moves)).collect();
        let mut own = self.load.to_vec();
        for (n, d) in self.dots.iter().enumerate().filter(|(n, _)| presses[*n]) {
            let force = self.hard[n] * into[n];
            for (node, much) in weights(self.space, d.bit, d.shares) {
                for (to, way) in own[3 * node..].iter_mut().zip([d.out.x, d.out.y, d.out.z]) {
                    *to -= force * much * way;
                }
            }
        }
        State { moves, own, into }
    }

    fn into(&self, d: &Dot, moves: &[f64]) -> f64 {
        let each = weights(self.space, d.bit, d.shares).map(|(node, much)| {
            let m = &moves[3 * node..3 * node + 3];
            much * (m[0] * d.out.x + m[1] * d.out.y + m[2] * d.out.z)
        });
        each.sum()
    }

    /// Goes down until each spot does what it should. `factor` solves for the spots that press
    pub(crate) fn settle(
        &self,
        mut presses: Vec<bool>,
        mut factor: impl FnMut(&[bool]) -> Result<Factor, Trouble>,
    ) -> Result<(Vec<f64>, Factor, Vec<bool>), Trouble> {
        let mut state: Option<State> = None;
        for _ in 0..STEPS {
            let solved = factor(&presses)?;
            let next = self.solve(&solved, &presses);
            let spots = || presses.iter().zip(&next.into).zip(&self.hard);
            let wrong = spots().filter(|((presses, into), _)| (**into > 0.0) != **presses);
            let wrong: f64 = wrong.map(|((_, into), hard)| hard * into.abs()).sum();
            if wrong <= LEFT * self.force {
                return Ok((next.moves, solved, presses));
            }
            let now = match state {
                None => next,
                Some(last) => self.lowest(last, &next),
            };
            presses = now.into.iter().map(|&into| into > 0.0).collect();
            state = Some(now);
        }
        Err(Trouble::Unsettled)
    }

    /// The state of least energy on the way from one to another
    fn lowest(&self, from: State, to: &State) -> State {
        let sum = |a: &[f64], b: &[f64], c: &[f64]| -> f64 {
            a.iter().zip(b).zip(c).map(|((a, b), c)| a * (b - c)).sum()
        };
        let way: Vec<f64> = to
            .moves
            .iter()
            .zip(&from.moves)
            .map(|(a, b)| a - b)
            .collect();
        let (first, more) = (
            sum(&way, &from.own, self.load),
            sum(&way, &to.own, &from.own),
        );
        let rises = |t: f64| {
            let spots = from.into.iter().zip(&to.into).zip(&self.hard);
            let push = spots.map(|((a, b), hard)| hard * (a + t * (b - a)).max(0.0) * (b - a));
            first + t * more + push.sum::<f64>() > 0.0
        };
        let (mut low, mut high) = (0.0, 1.0);
        if rises(1.0) {
            for _ in 0..50 {
                let middle = (low + high) / 2.0;
                if rises(middle) {
                    high = middle;
                } else {
                    low = middle;
                }
            }
        }
        let mix = |a: &[f64], b: &[f64]| -> Vec<f64> {
            a.iter().zip(b).map(|(a, b)| a + high * (b - a)).collect()
        };
        State {
            moves: mix(&from.moves, &to.moves),
            own: mix(&from.own, &to.own),
            into: mix(&from.into, &to.into),
        }
    }
}
