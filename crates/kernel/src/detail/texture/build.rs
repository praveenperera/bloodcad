//! The tool of a texture: the space between its net and a smooth surface

use super::super::error::{DetailError, DetailErrorKind};
use super::super::tool::{REACH_OUT, Tool};
use super::ends::OpenEdges;
use super::net::Net;
use super::sheet::{Corner, Kept, Limits, Sheet, Side};
use super::{Ends, Layout, Relief, Settings, TextureEnd};
use crate::faces::{END_FACE, FaceNumber, START_FACE};
use crate::ids::PointId;
use crate::skin::Span;
use crate::surface::Surface;
use crate::sweep::Soup;
use crate::trig::cos;
use crate::vector::{V3, v2};

/// The most triangles of the textured face before a Boolean joins those that lie in one plane, such
/// as the strips of a flute. More than this takes too long, unless the caller wants more in the end
const MOST_TOOL_TRIANGLES: usize = 1_000_000;

/// The tool for a texture
pub(super) struct TextureTool {
    pub(super) tool: Tool,
    /// How far its smooth side lies from the surface
    pub(super) away: f64,
    /// How far the steepest cell leans out, in degrees
    pub(super) overhang: f64,
    /// The faces beyond the open ends
    pub(super) end_faces: Vec<FaceNumber>,
    pub(super) open: OpenEdges,
    /// Whether the last face is the part of the textured one that comes out through the surface
    pub(super) has_rim: bool,
}

/// Which side of the tool a sheet is
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Facing {
    /// Its lower side, which looks down
    Down,
    Up,
}

/// The lower or the upper side of a tool
struct Shell {
    facing: Facing,
    sheet: Sheet,
    /// The corners that stay
    kept: Kept,
    /// The single height of a smooth side, or nothing for the textured one
    smooth: Option<f64>,
    /// The numbers of the points that the tool uses so far
    known: Vec<Option<PointId>>,
    /// The points past the open ends, from left to right
    past: Ends<Option<Vec<PointId>>>,
}

/// The map as it is drawn where it runs out
struct Shown {
    net: Net,
    /// The corners that moved for it. Triangles beside them get a face of their own
    moved: Vec<bool>,
}

impl Shown {
    fn has_moved(&self, c: Corner) -> bool {
        // a texture that does not run out moves nothing
        self.moved
            .get(self.net.cells.point(c.i, c.j))
            .copied()
            .unwrap_or(false)
    }
}

/// The triangles on their way into a solid
#[derive(Default)]
struct Build {
    soup: Soup,
    /// Triangles that wait for the face of the rim
    rim: Vec<[PointId; 3]>,
}

impl Build {
    fn add(&mut self, t: [PointId; 3], is_rim: bool) {
        if is_rim {
            self.rim.push(t);
        } else {
            self.soup.triangle(t);
        }
    }
}

impl Shell {
    /// The number that a corner has in the tool
    fn id(&mut self, soup: &mut Soup, c: Corner) -> PointId {
        let at = self.sheet.id(c);
        *self.known[at].get_or_insert_with(|| soup.points.push(self.sheet.points[at]))
    }

    /// The points along an edge: a row from left to right, or a column from below. Past an open end
    /// it goes on
    fn border(&mut self, soup: &mut Soup, side: Side) -> Vec<PointId> {
        let row = match side {
            Side::Low => &self.past.low,
            Side::High => &self.past.high,
            Side::Left | Side::Right => &None,
        };
        if let Some(row) = row {
            return row.clone();
        }
        let corner = |row: &Option<Vec<PointId>>| {
            let row = row.as_ref()?;
            match side {
                Side::Left => row.first().copied(),
                Side::Right => row.last().copied(),
                Side::Low | Side::High => None,
            }
        };
        let (before, after) = (corner(&self.past.low), corner(&self.past.high));
        let along = self.sheet.border(side, &self.kept);
        let along: Vec<PointId> = along.into_iter().map(|c| self.id(soup, c)).collect();
        before.into_iter().chain(along).chain(after).collect()
    }
}

impl Layout {
    /// The points and the creases of a side of the tool
    fn sheet(&self, net: &Net, smooth: Option<f64>) -> Sheet {
        let (cell, cells) = (self.cell(), &self.cells);
        let (across, up) = (cells.across, cells.up);
        let mut points = Vec::with_capacity((up + 1) * (across + 1));
        for j in 0..=up {
            for i in 0..=across {
                let p = v2(cell.x * i as f64, cell.y * j as f64) - self.size * 0.5;
                points.push(self.ground.over(p, smooth.unwrap_or_else(|| net.at(i, j))));
            }
        }
        let mut rising = Vec::with_capacity(up * across);
        for j in 0..up {
            for i in 0..across {
                // the crease follows the ridge or the valley
                let step = |a: (usize, usize), b: (usize, usize)| {
                    (net.at(a.0, a.1) - net.at(b.0, b.1)).abs()
                };
                rising.push(
                    smooth.is_some()
                        || step((i, j), (i + 1, j + 1)) <= step((i + 1, j), (i, j + 1)),
                );
            }
        }
        Sheet {
            across,
            up,
            closes: cells.closes,
            rise: cells.rise,
            points,
            rising,
        }
    }

    /// Lets a texture that runs out go on through the surface at its edges
    ///
    /// It stays `margin` off the surface everywhere else, and there that would leave a step. Seen
    /// from below, a step hangs over
    fn come_out(&self, net: &Net, margin: f64, relief: Relief, o: &Settings) -> Shown {
        let mut out = Shown {
            net: net.clone(),
            moved: vec![false; net.heights.len()],
        };
        // the whole fade takes part in it, so it gets steeper by as little as it can
        let run = o.fade.max(self.cell().x).max(self.cell().y);
        for j in 0..=self.cells.up {
            for i in 0..self.cells.columns() {
                let share = self.edge_gap(i, j, o.ends) / run;
                if share >= 1.0 {
                    continue;
                }
                let at = self.cells.point(i, j);
                let lift = 2.0 * margin * (1.0 - share);
                out.net.heights[at] += match relief {
                    Relief::Raised => -lift,
                    Relief::Engraved => lift,
                };
                out.moved[at] = true;
            }
        }
        out
    }

    /// The space between the net and a smooth surface, which lies `margin` below a raised texture
    /// and above an engraved one, or a little farther away where the texture runs out
    pub(super) fn tool(
        &self,
        net: Net,
        margin: f64,
        relief: Relief,
        o: &Settings,
    ) -> Result<TextureTool, DetailError> {
        let (runs_out, cell) = (o.fade > 0.0, self.cell());
        let chord = o.tolerance.chord;
        // where it runs out both sheets nearly meet. On a bent surface each may leave its corners by
        // the tolerance, and so may their creases if they run across each other
        let away = if runs_out {
            let bent = if self.ground.is_flat() {
                0.0
            } else {
                3.0 * chord
            };
            margin + REACH_OUT + bent
        } else {
            margin
        };
        let smooth = match relief {
            Relief::Raised => -away,
            Relief::Engraved => away,
        };
        let shown = if runs_out {
            self.come_out(&net, margin, relief, o)
        } else {
            Shown {
                net,
                moved: Vec::new(),
            }
        };
        let heights = match relief {
            Relief::Raised => [Some(smooth), None],
            Relief::Engraved => [None, Some(smooth)],
        };
        let [low, high] = heights.map(|h| self.sheet(&shown.net, h));
        let out = high
            .points
            .iter()
            .zip(&low.points)
            .map(|(&top, &foot)| (top - foot).unit())
            .collect::<Vec<V3>>();
        // a triangle turns by one step of the tolerance at most. The tool stands straight out of the
        // surface
        let limits = Limits {
            chord,
            slide: 0.25 * cell.x.min(cell.y),
            out,
            turn: cos(o.tolerance.step) - 1e-12,
        };
        let (mut floor, mut lid) = (low.sifted(&limits), high.sifted(&limits));
        low.match_edges(&mut floor, &mut lid);
        let ends = self.past_ends(o.ends, o.relief, smooth)?;
        let shell = |facing: Facing, sheet: Sheet, kept: Kept, smooth: Option<f64>| Shell {
            facing,
            known: vec![None; sheet.points.len()],
            sheet,
            kept,
            smooth,
            past: Ends::default(),
        };
        let mut foot = shell(Facing::Down, low, floor, heights[0]);
        let mut top = shell(Facing::Up, high, lid, heights[1]);
        let mut build = Build::default();
        for shell in [&mut foot, &mut top] {
            let first = build.soup.triangle_count();
            self.add_shell(shell, &shown, ends, &mut build);
            let most = MOST_TOOL_TRIANGLES.max(o.most_triangles);
            if shell.smooth.is_none() && build.soup.triangle_count() - first > most {
                return Err(DetailErrorKind::TooFine.into());
            }
        }
        let mut end_faces = Vec::new();
        for (n, side) in foot.sheet.open_sides().into_iter().enumerate() {
            let is_open = match side {
                Side::Low => ends.low.is_some(),
                Side::High => ends.high.is_some(),
                Side::Left | Side::Right => false,
            };
            if is_open {
                end_faces.push(FaceNumber::wall(n));
            }
            let (foot, top) = (
                foot.border(&mut build.soup, side),
                top.border(&mut build.soup, side),
            );
            build.soup.begin(Surface::Free);
            for k in 1..foot.len() {
                // seen from outside, a wall runs to the right
                let (a, b) = match side {
                    Side::Low | Side::Right => (k - 1, k),
                    Side::High | Side::Left => (k, k - 1),
                };
                build.soup.quad([foot[a], foot[b], top[b], top[a]]);
            }
        }
        let has_rim = !build.rim.is_empty();
        if has_rim {
            build.soup.begin(Surface::Free);
            for t in build.rim {
                build.soup.triangle(t);
            }
        }
        let solid = build.soup.into_solid()?;
        // over a sharp bend the triangles can cross although the surface does not
        if !self.ground.is_even()
            && let Some(place) = solid.self_crossing()?
        {
            return Err(DetailErrorKind::TooDeep.at(place));
        }
        let textured = match relief {
            Relief::Raised => &top,
            Relief::Engraved => &foot,
        };
        Ok(TextureTool {
            tool: Tool {
                solid,
                lows: vec![START_FACE],
                highs: vec![END_FACE],
            },
            away,
            overhang: textured.sheet.steepest_lean(self.ground.upright()),
            end_faces,
            open: self.open_edges(o.ends, o.relief, smooth),
            has_rim,
        })
    }

    /// Adds a side of the tool, and what goes on past its open ends
    fn add_shell(&self, t: &mut Shell, shown: &Shown, ends: Ends<Option<f64>>, b: &mut Build) {
        let half = self.size * 0.5;
        let along = Span {
            low: -half.y,
            high: half.y,
        };
        b.soup.begin(match t.smooth {
            Some(h) => self.ground.surface_at(h, t.facing == Facing::Down, along),
            None => Surface::Free,
        });
        let turned = |[p, q, r]: [PointId; 3], facing: Facing| match facing {
            Facing::Down => [r, q, p],
            Facing::Up => [p, q, r],
        };
        let is_textured = t.smooth.is_none();
        for corners in t.sheet.triangles(&t.kept) {
            let ids = corners.map(|c| t.id(&mut b.soup, c));
            let is_rim = is_textured && corners.iter().any(|&c| shown.has_moved(c));
            b.add(turned(ids, t.facing), is_rim);
        }
        for (side, away) in [(Side::Low, ends.low), (Side::High, ends.high)] {
            let Some(away) = away else { continue };
            let is_low = side == Side::Low;
            let spots = t.sheet.border(side, &t.kept);
            let y = if is_low {
                -half.y - away
            } else {
                half.y + away
            };
            let mut line: Vec<PointId> = Vec::with_capacity(spots.len());
            for (n, s) in spots.iter().enumerate() {
                // the seam has one point
                if self.cells.closes && n + 1 == spots.len() {
                    line.push(line[0]);
                    break;
                }
                let p = v2(self.cell().x * s.i as f64 - half.x, y);
                let height = t.smooth.unwrap_or_else(|| shown.net.at(s.i, s.j));
                line.push(b.soup.points.push(self.ground.over(p, height)));
            }
            for m in 1..spots.len() {
                let (from, to) = (t.id(&mut b.soup, spots[m - 1]), t.id(&mut b.soup, spots[m]));
                let [p, q, r, s] = if is_low {
                    [line[m - 1], line[m], to, from]
                } else {
                    [from, to, line[m], line[m - 1]]
                };
                let is_rim =
                    is_textured && (shown.has_moved(spots[m - 1]) || shown.has_moved(spots[m]));
                let halves = match t.facing {
                    Facing::Down => [[s, r, q], [s, q, p]],
                    Facing::Up => [[p, q, r], [p, r, s]],
                };
                for half in halves {
                    b.add(half, is_rim);
                }
            }
            *(if is_low {
                &mut t.past.low
            } else {
                &mut t.past.high
            }) = Some(line);
        }
    }

    /// How far a corner of the net is from the nearest edge where the texture ends on the surface
    pub(super) fn edge_gap(&self, i: usize, j: usize, ends: Ends<TextureEnd>) -> f64 {
        let (cell, cells) = (self.cell(), &self.cells);
        let mut near = f64::INFINITY;
        if ends.low == TextureEnd::Inside && cells.rise.has_low_edge() {
            near = near.min(j as f64 * cell.y);
        }
        if ends.high == TextureEnd::Inside && cells.rise.has_high_edge() {
            near = near.min((cells.up - j) as f64 * cell.y);
        }
        if !cells.closes {
            near = near.min(i.min(cells.across - i) as f64 * cell.x);
        }
        near
    }
}
