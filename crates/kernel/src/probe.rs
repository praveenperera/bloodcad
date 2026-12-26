//! Many questions about small places of one solid

use crate::bounds::Bounds;
use crate::ids::{Id, Triangle};
use crate::solid::Solid;
use crate::tree::TreeKind;
use crate::vector::{V3, v3};
use crate::winding::Surrounding;

/// A solid that is ready to tell for many places whether they are inside, and which faces are close
#[derive(Clone, Debug)]
pub struct Probe {
    around: Surrounding,
}

impl Solid {
    /// Prepares for many small places, which is faster than to ask [`contains`](Self::contains) for
    /// each
    pub fn probe(&self) -> Probe {
        Probe {
            around: Surrounding::of(self, &self.tree(0.0)),
        }
    }
}

/// One triangle of a solid returned by [`Probe::faces_near_indexed`] with its original face index
#[derive(Clone, Copy, Debug)]
pub struct ProbeFace {
    /// Index of this triangle in the solid
    pub face: Triangle,
    /// Corner positions of the triangle in world coordinates
    pub corners: [V3; 3],
}

impl Probe {
    /// Whether a point is inside. A point on the surface may count as either
    pub fn contains(&self, p: V3) -> bool {
        self.around.winding(p, &mut Vec::new()) > 0.5
    }

    /// The corners of all faces whose box comes this close to a point along each axis
    pub fn faces_near(&self, p: V3, reach: f64) -> Vec<[V3; 3]> {
        self.faces_near_indexed(p, reach)
            .into_iter()
            .map(|f| f.corners)
            .collect()
    }

    /// All faces whose box comes this close to a point along each axis, with their original solid
    /// triangle indices
    pub fn faces_near_indexed(&self, p: V3, reach: f64) -> Vec<ProbeFace> {
        let by = v3(reach, reach, reach);
        let room = Bounds {
            low: p - by,
            high: p + by,
        };
        let mut out = Vec::new();
        let mut stack = vec![0usize];
        while let Some(i) = stack.pop() {
            let node = self.around.nodes[i];
            if !node.bounds.touches(room) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    let range = TreeKind::leaf(first, count);
                    let faces = &self.around.triangles[range.clone()];
                    let order = &self.around.order[range];
                    for (&corners, &face) in faces.iter().zip(order.iter()) {
                        if Bounds::of(&corners).touches(room) {
                            out.push(ProbeFace {
                                face: Triangle::new(face as usize),
                                corners,
                            });
                        }
                    }
                }
                TreeKind::Branch { right } => stack.extend([right as usize, i + 1]),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitive::{BoxPosition, RingOptions, block, sphere};

    #[test]
    fn a_probe_says_what_the_solid_says() {
        let ball = sphere(6.0, RingOptions::default()).unwrap();
        let hollow = ball
            .cut(&block(v3(4.0, 4.0, 30.0), BoxPosition::Center(v3(0.0, 0.0, 0.0))).unwrap())
            .unwrap();
        let probe = hollow.probe();
        let mut inside = 0;
        for i in 0..1000 {
            let at = |k: i32| f64::from(i / k % 10) * 1.45 - 6.6;
            let p = v3(at(1), at(10), at(100));
            assert_eq!(probe.contains(p), hollow.contains(p), "{p:?}");
            inside += usize::from(probe.contains(p));
        }
        assert!((100..600).contains(&inside), "{inside}");
    }

    #[test]
    fn faces_near_a_place_are_all_whose_box_is_there() {
        let s = sphere(6.0, RingOptions::default()).unwrap();
        let p = v3(4.0, 3.0, 2.0);
        let is_near = |f: &[V3; 3]| {
            let b = Bounds::of(f);
            let gap = |low: f64, high: f64, at: f64| (low - at).max(at - high);
            [
                gap(b.low.x, b.high.x, p.x),
                gap(b.low.y, b.high.y, p.y),
                gap(b.low.z, b.high.z, p.z),
            ]
            .iter()
            .all(|&g| g <= 1.5)
        };
        let wanted = s.places().filter(is_near).count();
        let probe = s.probe();
        assert_eq!(probe.faces_near(p, 1.5).len(), wanted);
        let indexed = probe.faces_near_indexed(p, 1.5);
        assert_eq!(indexed.len(), wanted);
        for hit in indexed {
            assert_eq!(s.triangle(hit.face), hit.corners);
            assert!(is_near(&hit.corners));
        }
        assert!(wanted > 10 && wanted < s.triangle_count() / 2);
    }
}
