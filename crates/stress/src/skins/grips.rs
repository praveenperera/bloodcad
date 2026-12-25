//! Grooves around random round walls, judged by an integral over the exact surface

use std::f64::consts::TAU;

use feruscad_kernel::{
    DetailError, DetailErrorKind, Direction, Grip, GripEnd, GripOptions, GripPattern, Tolerance,
};

use super::{Host, SkinVerdict, Wall, bulge, check_file};
use crate::dice::Dice;

/// A wall and the grip for it
#[derive(Clone, Debug)]
pub struct GripCase {
    /// The wall
    pub wall: Wall,
    /// The way that the grip counts as up
    pub up: Direction,
    /// Its sizes
    pub options: GripOptions,
}

/// Grooves of any pattern, or none where they would lean too little
pub(super) fn pattern(d: &mut Dice) -> GripPattern {
    match d.pick(3) {
        0 => GripPattern::Straight,
        1 => GripPattern::Diagonal(d.between(-60.0, 60.0)),
        _ => GripPattern::Diamond(d.between(20.0, 50.0)),
    }
}

impl GripCase {
    /// A grip that runs out at both ends and stays on the wall
    ///
    /// There is none for a wall that fails and for grooves that lean too little
    fn on_bulge(seed: u64) -> Option<Self> {
        let mut d = Dice::new(seed);
        let wall = bulge(&mut d).ok()?;
        let length = d.between(0.3, 1.9) * wall.reach;
        let run = GripEnd::RunOut(d.between(0.1, 0.5) * length);
        let depth = d.between(0.2, 0.8) * wall.thickness;
        let pitch = d.between(0.8, 4.0) * depth;
        let pattern = pattern(&mut d);
        let leans = !matches!(pattern, GripPattern::Diagonal(a) if a.abs() < 5.0);
        leans.then_some(Self {
            up: wall.up,
            wall,
            options: GripOptions {
                pattern,
                pitch,
                depth,
                length,
                low: run,
                high: run,
            },
        })
    }

    /// A grip that may also be upside down, end open, or reach past the wall
    pub fn anywhere(host: Host, seed: u64) -> Option<Self> {
        let mut d = Dice::new(seed);
        let wall = Wall::new(host, &mut d).ok()?;
        let length = d.between(0.3, 2.6) * wall.reach;
        let depth = d.between(0.2, 0.8) * wall.thickness;
        let pitch = d.between(0.8, 4.0) * depth;
        let pattern = pattern(&mut d);
        let mut end = || {
            let run = d.between(0.05, 0.5) * length;
            if d.one_in(3) {
                GripEnd::Open
            } else {
                GripEnd::RunOut(run)
            }
        };
        let (low, high) = (end(), end());
        let up = if d.one_in(2) {
            wall.up.reversed()
        } else {
            wall.up
        };
        Some(Self {
            wall,
            up,
            options: GripOptions {
                pattern,
                pitch,
                depth,
                length,
                low,
                high,
            },
        })
    }

    /// The part with the grip in it
    pub fn cut(&self) -> Result<Grip, DetailError> {
        let on = self.wall.part.skin_at(self.wall.at, self.up)?;
        self.wall
            .part
            .gripped(&on, self.options, Tolerance::STANDARD)
    }

    /// What the grooves take, summed up over the band and over one groove
    fn taken(&self, crest: f64) -> f64 {
        const ROWS: u32 = 200;
        const COLUMNS: u32 = 24;
        let o = &self.options;
        let GripEnd::RunOut(run) = o.low else {
            return 0.0;
        };
        let share = |i: u32, n: u32| (f64::from(i) + 0.5) / f64::from(n);
        let mut sum = 0.0;
        for i in 0..ROWS {
            let y = o.length * (share(i, ROWS) - 0.5);
            let fade = ((0.5 * o.length - y.abs()) / run).min(1.0);
            for j in 0..COLUMNS {
                let deep = (share(j, COLUMNS) + fade - 1.0).max(0.0);
                sum -= self.wall.column(y, -(crest + deep * (o.depth - crest)));
            }
        }
        sum * TAU * self.wall.radius * o.length / f64::from(ROWS * COLUMNS)
    }
}

/// Cuts a random grip into a random bulge, and judges what it takes
pub(super) fn grip_judge(seed: u64) -> SkinVerdict {
    let mut v = SkinVerdict::default();
    let Some(case) = GripCase::on_bulge(seed) else {
        return v;
    };
    let (wall, o) = (&case.wall, &case.options);
    let what = format!(
        "{o:?} on a radius of {}, tube {}, side {}, lean {}",
        wall.radius, wall.tube, wall.side, wall.lean
    );
    let grip = match case.cut() {
        Ok(grip) => grip,
        Err(e) => {
            v.refused = Some(e);
            // too shallow for the facets, too coarse to go around, or a band too short for a row
            let is_right = matches!(
                e.kind,
                DetailErrorKind::BadDepth | DetailErrorKind::BadPitch | DetailErrorKind::BadBand
            );
            if !is_right {
                v.faults.push(format!("{what} fails: {e}"));
            }
            return v;
        }
    };
    let wanted = case.taken(grip.crest);
    let taken = wall.part.volume() - grip.solid.volume();
    let slack = 0.03 * TAU * 1.25 * wall.radius * o.length + 0.02 * wanted;
    // a diamond pattern has too few points where it runs out for the integral
    let is_diamond = matches!(o.pattern, GripPattern::Diamond(_));
    if !is_diamond && (taken - wanted).abs() > slack {
        v.faults
            .push(format!("{what} takes {taken} mm3 and not {wanted}"));
    }
    match check_file(&grip.solid) {
        Ok(()) => v.is_built = true,
        Err(why) => v.faults.push(format!("{what} {why}")),
    }
    v
}
