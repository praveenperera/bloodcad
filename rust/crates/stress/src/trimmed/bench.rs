//! Builds a body somewhere in space from places in a frame of its own

use bloodcad_kernel::{
    Affine, Axis, CornerNumber, Direction, EdgeCurve, EdgeSpline, EdgeUse, ORIGIN, ShapeError,
    Surface, TrimmedBody, TrimmedEdge, TrimmedFace, TrimmedSurface, V3, v3,
};

use crate::dice::Dice;

/// A body that is being built
pub(super) struct Bench {
    pub(super) frame: Affine,
    pub(super) body: TrimmedBody,
}

/// A curve in the frame of a bench
#[derive(Clone, Debug)]
pub(super) enum Bend {
    Line,
    Ellipse {
        center: V3,
        x: V3,
        y: V3,
    },
    Hyperbola {
        center: V3,
        x: V3,
        y: V3,
    },
    Parabola {
        tip: V3,
        x: V3,
        y: V3,
    },
    /// A spline of any degree
    Spline {
        controls: Vec<V3>,
        weights: Vec<f64>,
        knots: Vec<f64>,
    },
}

/// The knots of a spline of one piece
pub(super) fn one_piece(degree: usize) -> Vec<f64> {
    [0.0, 1.0].map(|k| vec![k; degree + 1]).concat()
}

impl Bench {
    /// Half of all bodies are level, as most parts are
    pub(super) fn new(d: &mut Dice) -> Self {
        let frame = if d.one_in(2) {
            Affine::shift(ORIGIN)
        } else {
            d.place(20.0)
        };
        Self {
            frame,
            body: TrimmedBody::default(),
        }
    }

    pub(super) fn corner(&mut self, p: V3) -> CornerNumber {
        self.body.corners.push(self.frame.point(p))
    }

    pub(super) fn way(&self, v: V3) -> Direction {
        Direction::new(self.frame.vector(v)).expect("a turned direction is one")
    }

    /// The axis upward through a place, or downward
    pub(super) fn upright(&self, through: V3, is_up: bool) -> Axis {
        Axis {
            through: self.frame.point(through),
            direction: self.way(v3(0.0, 0.0, if is_up { 1.0 } else { -1.0 })),
        }
    }

    pub(super) fn flat(&self, through: V3, outward: V3) -> TrimmedSurface {
        TrimmedSurface::Plain(Surface::Flat {
            through: self.frame.point(through),
            outward: self.way(outward),
        })
    }

    pub(super) fn curve(&self, bend: &Bend) -> Result<EdgeCurve, ShapeError> {
        let m = self.frame;
        Ok(match bend {
            Bend::Line => EdgeCurve::Line,
            &Bend::Ellipse { center, x, y } => EdgeCurve::Ellipse {
                center: m.point(center),
                x: m.vector(x),
                y: m.vector(y),
            },
            &Bend::Hyperbola { center, x, y } => EdgeCurve::Hyperbola {
                center: m.point(center),
                x: m.vector(x),
                y: m.vector(y),
            },
            &Bend::Parabola { tip, x, y } => EdgeCurve::Parabola {
                tip: m.point(tip),
                x: m.vector(x),
                y: m.vector(y),
            },
            Bend::Spline {
                controls,
                weights,
                knots,
            } => EdgeCurve::Spline(EdgeSpline::weighted(
                knots.len() - controls.len() - 1,
                controls.iter().map(|&p| m.point(p)).collect(),
                knots,
                weights,
            )?),
        })
    }

    /// An edge along a curve, which is stored either way around
    pub(super) fn edge(
        &mut self,
        [from, to]: [CornerNumber; 2],
        bend: &Bend,
        d: &mut Dice,
    ) -> Result<EdgeUse, ShapeError> {
        let curve = self.curve(bend)?;
        let reversed = d.one_in(3);
        let [from, to] = if reversed { [to, from] } else { [from, to] };
        let edge = self.body.edges.push(TrimmedEdge {
            from,
            to,
            curve,
            reversed,
        });
        Ok(EdgeUse {
            edge,
            forward: !reversed,
        })
    }

    pub(super) fn face(&mut self, surface: TrimmedSurface, outlines: Vec<Vec<EdgeUse>>) {
        self.body.faces.push(TrimmedFace {
            surface,
            outlines,
            is_open_side: false,
        });
    }

    /// How many faces a solid has for the ones from `first` on. Neighbors on one plain surface are
    /// one face
    pub(super) fn pieces_from(&self, first: usize) -> usize {
        let plain = |f: &TrimmedFace| match f.surface {
            TrimmedSurface::Plain(s) => Some(s),
            TrimmedSurface::Spline { .. } => None,
        };
        let own: Vec<_> = self.body.faces.iter().skip(first).map(plain).collect();
        let is_joined =
            |p: &&[Option<Surface>]| matches!(p, [Some(a), Some(b)] if a.is_flush_with(*b));
        own.len() - own.windows(2).filter(is_joined).count()
    }

    /// The same body whose faces share nothing, and some rings of it run the wrong way
    pub(super) fn taken_apart(self, d: &mut Dice) -> Self {
        let mut apart = TrimmedBody::default();
        for f in self.body.faces.iter() {
            let mut corners = Vec::new();
            let mut edges = Vec::new();
            let mut outlines = Vec::new();
            for outline in &f.outlines {
                let mut own = Vec::new();
                for u in outline {
                    let known = edges.iter().find(|(old, _)| *old == u.edge);
                    let copy = if let Some(&(_, copy)) = known {
                        copy
                    } else {
                        let e = &self.body.edges[u.edge];
                        let [from, to] = [e.from, e.to].map(|c| {
                            let known = corners.iter().find(|(old, _)| *old == c);
                            if let Some(&(_, copy)) = known {
                                return copy;
                            }
                            let copy = apart.corners.push(self.body.corners[c] + d.shift(1e-6));
                            corners.push((c, copy));
                            copy
                        });
                        let is_turned = d.one_in(2);
                        let edge = apart.edges.push(TrimmedEdge {
                            from: if is_turned { to } else { from },
                            to: if is_turned { from } else { to },
                            curve: e.curve.clone(),
                            reversed: e.reversed != is_turned,
                        });
                        let copy = EdgeUse {
                            edge,
                            forward: !is_turned,
                        };
                        edges.push((u.edge, copy));
                        copy
                    };
                    own.push(EdgeUse {
                        edge: copy.edge,
                        forward: copy.forward == u.forward,
                    });
                }
                outlines.push(own);
            }
            // the outlines of a flat face tell which way is right
            let is_flat = matches!(f.surface, TrimmedSurface::Plain(Surface::Flat { .. }));
            let is_ring = outlines.len() == 2 && outlines.iter().all(|o| o.len() == 1);
            if !is_flat && is_ring && d.one_in(3) {
                for u in outlines.iter_mut().flatten() {
                    *u = u.turned();
                }
            }
            apart.faces.push(TrimmedFace {
                surface: f.surface.clone(),
                outlines,
                is_open_side: f.is_open_side,
            });
        }
        Self {
            frame: self.frame,
            body: apart,
        }
    }
}
