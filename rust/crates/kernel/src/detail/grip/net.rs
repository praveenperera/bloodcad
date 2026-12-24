//! The floor of a grip as a net of points that closes around the part

use std::f64::consts::{PI, TAU};

use super::super::error::{DetailError, DetailErrorKind};
use super::super::tool::{REACH_OUT, Tool};
use super::{GripOptions, GripPattern};
use crate::error::ShapeErrorKind::Tangled;
use crate::faces::{END_FACE, START_FACE};
use crate::ids::{Id, PointId};
use crate::skin::Span;
use crate::skin::turned::Turned;
use crate::surface::Surface;
use crate::sweep::Soup;
use crate::tolerance::{MOST_TRIANGLES, SPECK};
use crate::trig::{atan, cos, tan};

/// How fine the net has to be
#[derive(Clone, Copy, Debug)]
pub(super) struct NetLimits {
    /// The fewest points from the bottom of a groove to the next crest
    pub(super) least: usize,
    /// The largest turn of a triangle around the axis
    pub(super) step: f64,
    /// The farthest that two rows may be apart
    pub(super) tall: f64,
}

/// A row of points around the part
#[derive(Clone, Copy, Debug)]
struct GripRow {
    /// Where it lies along the surface
    s: f64,
    /// How far it is turned, so that points follow a diagonal groove
    turn: f64,
}

/// Points on the crests, on the bottoms of the grooves and where they cross
pub(super) struct GripNet {
    /// Points in each row
    around: usize,
    rows: Vec<GripRow>,
    /// The part of the full depth at each point, row by row
    share: Vec<f64>,
    /// Whether the crease in the cell after each point rises to the right
    rising: Vec<bool>,
    pub(super) degrees: f64,
}

/// What the grooves do between two rows
///
/// The depths of the rows do not tell. Where nothing fades they can still differ in the last bit, and
/// the few long triangles of a run would then cut across the round part, deeper than the grooves
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fade {
    /// They get deeper
    In,
    /// They keep their full depth
    Even,
    /// They run out
    Out,
}

/// A ring of the lid over a grip
#[derive(Clone, Copy, Debug)]
struct GripRing {
    row: GripRow,
    /// By how many points it is turned back against the ring before it
    back: usize,
}

/// Share of the full depth at a phase: 1 in the middle of a groove, 0 on the crest between two
fn groove_share(phase: f64) -> f64 {
    (1.0 - 2.0 * (phase - phase.floor())).abs()
}

/// Refuses a net with too many triangles
fn check_count(triangles: f64) -> Result<(), DetailErrorKind> {
    if triangles <= MOST_TRIANGLES as f64 {
        Ok(())
    } else {
        Err(DetailErrorKind::TooFine)
    }
}

impl GripOptions {
    /// The fewest points per groove, from `halves` on, that put a row of a diamond pattern at the
    /// full depth
    fn fine_enough(&self, count: usize, halves: usize) -> Result<usize, DetailErrorKind> {
        let reaches = |finer: &usize| {
            let rows = count * finer;
            (0..=rows)
                .any(|j| self.end_share(self.length * (j as f64 / rows as f64 - 0.5)) > 1.0 - 1e-9)
        };
        (halves..=8 * halves)
            .find(reaches)
            .ok_or(DetailErrorKind::BadBand)
    }
}

impl GripNet {
    pub(super) fn new(
        o: &GripOptions,
        grooves: usize,
        radius: f64,
        limits: NetLimits,
    ) -> Result<Self, DetailErrorKind> {
        match o.pattern {
            GripPattern::Diamond(degrees) => {
                let pitch = TAU * radius / grooves as f64;
                Self::diamonds(o, degrees, pitch, grooves, limits)
            }
            GripPattern::Straight | GripPattern::Diagonal(_) => {
                Self::grooves(o, grooves, radius, limits)
            }
        }
    }

    fn diamonds(
        o: &GripOptions,
        degrees: f64,
        pitch: f64,
        grooves: usize,
        limits: NetLimits,
    ) -> Result<Self, DetailErrorKind> {
        let wanted = 0.5 * pitch / tan(degrees * PI / 180.0);
        let count = (o.length / wanted).round().max(1.0);
        let finest = (o.length / (count * limits.tall)).ceil() as usize;
        let halves = limits.least.max(finest);
        check_count(count * 4.0 * grooves as f64 * halves as f64 * halves as f64)?;
        // a row has to lie where the cutter is all the way down, or no groove gets its depth
        let halves = o.fine_enough(count as usize, halves)?;
        let around = 2 * grooves * halves;
        check_count(count * (2 * around * halves) as f64)?;
        let lines = count as usize * halves;
        let mut net = Self {
            around,
            rows: Vec::with_capacity(lines + 1),
            share: Vec::with_capacity((lines + 1) * around),
            rising: Vec::with_capacity((lines + 1) * around),
            degrees: atan(0.5 * pitch * count / o.length) * 180.0 / PI,
        };
        let cells = (2 * halves) as f64;
        for j in 0..=lines {
            let s = o.length * j as f64 / lines as f64 - 0.5 * o.length;
            net.rows.push(GripRow { s, turn: 0.0 });
            let fade = o.end_share(s);
            for i in 0..around {
                // both families of grooves, and the deeper one wins
                let (p, q) = (i as f64 / cells, j as f64 / cells);
                let deeper = groove_share(p + q).max(groove_share(p - q));
                net.share.push((deeper + fade - 1.0).max(0.0));
                net.rising.push((i / halves + j / halves).is_multiple_of(2));
            }
        }
        Ok(net)
    }

    /// Grooves that all run one way
    fn grooves(
        o: &GripOptions,
        grooves: usize,
        radius: f64,
        limits: NetLimits,
    ) -> Result<Self, DetailErrorKind> {
        let NetLimits { least, step, tall } = limits;
        // where a groove gets narrower, its edge moves on by one point in each row
        let halves = o.runs().fold(least, |halves, run| {
            halves.max((run / tall).ceil() as usize)
        });
        let around = 2 * grooves * halves;
        let degrees = o.pattern.degrees();
        let slope = tan(degrees * PI / 180.0) / radius;
        let half = 0.5 * o.length;
        let mut places = vec![-half];
        // what the grooves do between each place and the next one
        let mut fades = Vec::new();
        let mut from = -half;
        let stops = [
            o.low.run().map(|run| (run - half, Fade::In)),
            o.high.run().map(|run| (half - run, Fade::Even)),
            Some((half, o.high.run().map_or(Fade::Even, |_| Fade::Out))),
        ];
        for (k, stop) in stops.into_iter().enumerate() {
            let Some((to, fade)) = stop else { continue };
            // both runs can meet, and an end can be open. The first run always has a length
            if k > 0 && to <= from + SPECK {
                continue;
            }
            let count = if fade != Fade::Even {
                halves as f64
            } else {
                let twist = (step - TAU / around as f64).max(0.5 * step);
                ((to - from) * slope.abs() / twist)
                    .ceil()
                    .max(((to - from) / tall).ceil())
                    .max(1.0)
            };
            check_count((places.len() as f64 + count) * (2 * around) as f64)?;
            for n in 1..=count as usize {
                places.push(from + (to - from) * n as f64 / count);
                fades.push(fade);
            }
            from = to;
        }
        let mut share = Vec::with_capacity(places.len() * around);
        let mut rising = Vec::with_capacity(places.len() * around);
        for (j, &s) in places.iter().enumerate() {
            let fade = o.end_share(s);
            let lifts = fades.get(j) == Some(&Fade::Out);
            for i in 0..around {
                share.push((groove_share(i as f64 / (2 * halves) as f64) + fade - 1.0).max(0.0));
                rising.push((i / halves).is_multiple_of(2) != lifts);
            }
        }
        Ok(Self {
            around,
            rows: places
                .into_iter()
                .map(|s| GripRow { s, turn: s * slope })
                .collect(),
            share,
            rising,
            degrees,
        })
    }

    fn first(&self) -> GripRow {
        self.rows[0]
    }

    fn last(&self) -> GripRow {
        self.rows[self.rows.len() - 1]
    }

    /// The rings of the lid, from a little below the band to a little above it
    ///
    /// Its ends lean by 45 degrees, so no step stays where the band begins
    fn rings(&self, lean: f64, bends: bool) -> Vec<GripRing> {
        let turn = TAU / self.around as f64;
        let around = self.around as f64;
        let mut before = GripRow {
            s: self.first().s - lean,
            ..self.first()
        };
        let mut rings = vec![GripRing {
            row: before,
            back: 0,
        }];
        let last = self.rows.len() - 1;
        for (j, row) in self.rows.iter().enumerate().skip(1) {
            // a straight line needs no rings between its ends
            if j < last && !bends {
                continue;
            }
            // rings can be turned against each other by whole points
            let shift = ((row.turn - before.turn) / turn).round();
            let back = (shift - (shift / around).floor() * around) as usize % self.around;
            before = GripRow {
                s: if j < last { row.s } else { row.s + lean },
                ..*row
            };
            rings.push(GripRing { row: before, back });
        }
        rings
    }

    /// The space between the floor of the grip and a smooth surface over the part
    pub(super) fn tool(
        &self,
        k: &Turned,
        sag: f64,
        crest: f64,
        depth: f64,
        chord: f64,
    ) -> Result<Tool, DetailError> {
        let turn = TAU / self.around as f64;
        // both the floor and the surface have to stay clear of the axis
        let band = Span {
            low: self.first().s,
            high: self.last().s,
        };
        let below = Span {
            low: -depth,
            high: 0.0,
        };
        let reach = k.stretch(band, below)?;
        let mut soup = Soup::default();
        for (row, shares) in self.rows.iter().zip(self.share.chunks(self.around)) {
            for (i, share) in shares.iter().enumerate() {
                let height = -(crest + share * (depth - crest));
                soup.points
                    .push(k.place(turn * i as f64 + row.turn, row.s, height));
            }
        }
        // the facets of the outer surface sag towards the part, and those of a hole towards the axis.
        // The rings of the lid can be turned by half a point against each other
        let over = sag + reach.radii.high * (1.0 - cos(0.75 * turn)) + chord + REACH_OUT;
        // on a curve that closes both ends share what the band leaves free
        let lean = match k.lap {
            Some(lap) => (crest + over).min(0.4 * (lap - band.high + band.low)),
            None => crest + over,
        };
        let bends = reach.bends.high > 1e-9 || reach.bends.low < -1e-9;
        let rings = self.rings(lean, bends);
        let lid = Span {
            low: rings[0].row.s,
            high: rings[rings.len() - 1].row.s,
        };
        k.stretch(
            lid,
            Span {
                low: 0.0,
                high: over,
            },
        )?;
        let first_ring = soup.points.len();
        for ring in &rings {
            for i in 0..self.around {
                let at = k.place(turn * i as f64 + ring.row.turn, ring.row.s, over);
                soup.points.push(at);
            }
        }
        self.fill(&mut soup);
        let has_surface = !bends || lid.low >= k.own.low && lid.high <= k.own.high;
        soup.begin(if has_surface {
            k.surface_at(over, false)
        } else {
            Surface::Free
        });
        let around = self.around;
        let at = |first: usize, i: usize| PointId::new(first + i % around);
        for (r, ring) in rings.iter().enumerate().skip(1) {
            let (low, high) = (first_ring + (r - 1) * around, first_ring + r * around);
            let back = around - ring.back;
            for i in 0..around {
                soup.quad([
                    at(low, i),
                    at(low, i + 1),
                    at(high, i + 1 + back),
                    at(high, i + back),
                ]);
            }
        }
        let (top, edge) = (
            (self.rows.len() - 1) * around,
            first_ring + (rings.len() - 1) * around,
        );
        soup.begin(Surface::Free);
        for i in 0..around {
            let corners = [
                at(0, i),
                at(0, i + 1),
                at(first_ring, i + 1),
                at(first_ring, i),
            ];
            soup.quad(corners);
        }
        soup.begin(Surface::Free);
        for i in 0..around {
            soup.quad([at(top, i + 1), at(top, i), at(edge, i), at(edge, i + 1)]);
        }
        let solid = soup.into_solid()?;
        // steep flanks on a cone can lean over each other
        if let Some(place) = solid.self_crossing()? {
            return Err(Tangled.at(place).into());
        }
        Ok(Tool {
            solid,
            lows: vec![START_FACE],
            highs: vec![END_FACE],
        })
    }

    /// The triangles of the floor
    fn fill(&self, soup: &mut Soup) {
        let around = self.around;
        soup.begin(Surface::Free);
        for j in 0..self.rows.len() - 1 {
            for i in 0..around {
                let [a, b] = [j * around + i, j * around + (i + 1) % around];
                let is_rising = self.rising[a];
                let [a, b, c, d] = [a, b, b + around, a + around].map(PointId::new);
                if is_rising {
                    soup.triangle([c, b, a]);
                    soup.triangle([d, c, a]);
                } else {
                    soup.triangle([d, b, a]);
                    soup.triangle([d, c, b]);
                }
            }
        }
    }
}
