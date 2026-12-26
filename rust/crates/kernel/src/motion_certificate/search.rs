//! Witness search. Geometry queries here are used for candidate directions and diagnostics.

use std::collections::VecDeque;

use crate::budget::limit_now;
use crate::motion::map_of;
use crate::{Meeting, Motion, PartMove, PartTrack, Solid, V3, v3};

use super::{
    Certificate, Claim, NotClear, Options, Outcome, Pair, Part, Prepared, Span, Track, Unsupported,
    bounds, ordered, pairs, prepare, verify_with,
};

impl Motion {
    /// Searches for a certificate of clearance between every pair over the whole range.
    ///
    /// Each part can stay still, translate or turn about a fixed axis. All pairs must be
    /// strictly separated, including stationary and co-moving pairs. The claim uses the
    /// convex hulls of the modeled facets. Paths and permitted contact are unsupported.
    pub fn certify_clearance(&self, gap: f64, options: Options) -> Outcome {
        use Outcome::{Holds, NotClear as Unclear, Unsupported as Outside};

        if self.touching().next().is_some() {
            return Outside(Unsupported::Contact);
        }
        let parts: Vec<_> = self.parts().collect();
        let mut tracks = Vec::with_capacity(parts.len());
        for part in &parts {
            let PartTrack::Moves(moves) = part.track else {
                return Outside(Unsupported::Track);
            };
            let track = match moves.as_slice() {
                [] => Track::Still,
                [PartMove::Slide { along, ratio }] => Track::Slide {
                    direction: coordinates(along.vector()),
                    ratio: *ratio,
                },
                [PartMove::Turn { around, ratio }] => Track::Turn {
                    through: coordinates(around.through),
                    direction: coordinates(around.direction.vector()),
                    ratio: *ratio,
                },
                _ => return Outside(Unsupported::Track),
            };
            tracks.push(track);
        }
        let claim = Claim {
            range: self.certification_range(),
            gap,
            parts: parts
                .iter()
                .zip(tracks)
                .map(|(part, track)| Part {
                    name: part.name.into(),
                    vertices: part
                        .solid
                        .points()
                        .iter()
                        .copied()
                        .map(coordinates)
                        .collect(),
                    track,
                })
                .collect(),
        };
        let Some(prepared) = prepare(&claim) else {
            return Outside(Unsupported::Input);
        };
        let mut proof = Vec::new();
        let mut left = options.max_intervals;
        for indices in pairs(parts.len()) {
            let prepared = indices.map(|i| &prepared[i]);
            let geometry = indices.map(|i| {
                let PartTrack::Moves(moves) = parts[i].track else {
                    unreachable!()
                };
                (&**parts[i].solid, moves.as_slice())
            });
            match search_pair(
                prepared,
                geometry,
                ordered(claim.range),
                gap,
                options.max_depth,
                &mut left,
            ) {
                Ok(spans) => proof.push(Pair {
                    parts: indices,
                    radii: prepared.map(|p| p.radius),
                    spans,
                }),
                Err(why) => return Unclear(why),
            }
        }
        let certificate = Certificate {
            claim,
            pairs: proof,
        };
        if verify_with(&certificate, || limit_now().is_none()) {
            Holds(certificate)
        } else {
            Unclear(NotClear::Exhausted)
        }
    }
}

fn coordinates(v: V3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

const PLANES: [[f64; 3]; 6] = [
    [1.0, 0.0, 0.0],
    [-1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, -1.0, 0.0],
    [0.0, 0.0, 1.0],
    [0.0, 0.0, -1.0],
];

fn search_pair(
    parts: [&Prepared<'_>; 2],
    geometry: [(&Solid, &[PartMove]); 2],
    range: [f64; 2],
    gap: f64,
    max_depth: u32,
    left: &mut usize,
) -> Result<Vec<Span>, NotClear> {
    // Visit coarse spans before their children so one near-tangency cannot consume all the
    // search effort before looking for a counterexample elsewhere in the range.
    let mut pending = VecDeque::from([(range, 0)]);
    let mut spans = Vec::new();
    let mut incomplete = false;
    while let Some((range @ [lo, hi], depth)) = pending.pop_front() {
        if *left == 0 || limit_now().is_some() {
            return Err(NotClear::Exhausted);
        }
        *left -= 1;
        let at = lo.midpoint(hi);
        let poses = parts.map(|p| p.pose(at));
        let witness = |normal| {
            let bounds = bounds(parts, poses, range, normal)?;
            bounds.proves(gap).then_some(Span {
                range,
                normal,
                separation: bounds.separation,
                loss: bounds.loss,
            })
        };
        if let Some(span) = PLANES.into_iter().find_map(witness) {
            spans.push(span);
            continue;
        }

        let maps = geometry.map(|(_, moves)| map_of(moves, at));
        let centers =
            std::array::from_fn::<_, 2, _>(|i| maps[i].point(geometry[i].0.bounds().center()));
        if let Some(span) = witness(normal(centers[1] - centers[0])) {
            spans.push(span);
            continue;
        }
        if let [Ok(a), Ok(b)] = std::array::from_fn(|i| geometry[i].0.moved(maps[i])) {
            let closest = a.closest_points(&b).map_err(|_| NotClear::Exhausted)?;
            if let Some(span) = witness(normal(closest.second - closest.first)) {
                spans.push(span);
                continue;
            }
            let measured = a.meeting(&b).map_err(|_| NotClear::Exhausted)?;
            let sample = |gap| NotClear::Sample {
                parts: parts.map(|p| p.part.name.clone()),
                at,
                gap,
            };
            match measured {
                Meeting::Apart { gap: found } if found < gap => return Err(sample(Some(found))),
                Meeting::Overlaps { .. } => return Err(sample(Some(0.0))),
                Meeting::Unclear if closest.distance == 0.0 => return Err(sample(None)),
                _ => {}
            }
        }

        if depth >= max_depth || !(lo < at && at < hi) {
            incomplete = true;
        } else {
            pending.extend([([lo, at], depth + 1), ([at, hi], depth + 1)]);
        }
    }
    if incomplete {
        return Err(NotClear::Exhausted);
    }
    spans.sort_by(|a, b| a.range[0].total_cmp(&b.range[0]));
    Ok(spans)
}

fn normal(v: V3) -> [f64; 3] {
    let most = v.x.abs().max(v.y.abs()).max(v.z.abs());
    if most == 0.0 || !most.is_finite() {
        coordinates(v3(0.0, 0.0, 0.0))
    } else {
        coordinates(v3(v.x / most, v.y / most, v.z / most))
    }
}
