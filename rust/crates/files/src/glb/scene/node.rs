//! Places in a scene

use bloodcad_kernel::{Affine, ORIGIN, v3};
use serde::Deserialize;

use super::super::json::{Anything, Object, Whole, given};
use super::{Extensions, Form, Mesh, Node, existing, is_mixed, name_of};

#[derive(Deserialize)]
pub(super) struct NodeEntry {
    #[serde(default)]
    name: String,
    #[serde(default)]
    children: Vec<Whole>,
    #[serde(default, deserialize_with = "given")]
    mesh: Option<Whole>,
    #[serde(default, deserialize_with = "given")]
    weights: Option<Vec<f64>>,
    skin: Option<Anything>,
    #[serde(default, deserialize_with = "given")]
    matrix: Option<[f64; 16]>,
    #[serde(default, deserialize_with = "given")]
    scale: Option<[f64; 3]>,
    #[serde(default, deserialize_with = "given")]
    rotation: Option<[f64; 4]>,
    #[serde(default, deserialize_with = "given")]
    translation: Option<[f64; 3]>,
    #[serde(default)]
    extensions: Object<Extensions>,
}

impl NodeEntry {
    pub(super) fn checked(self, meshes: &[Mesh], nodes: usize) -> Option<Node> {
        let mesh = self.mesh.map(|m| m.0);
        let form = match mesh {
            None => Form::AsStored,
            Some(m) => {
                let own = meshes.get(m)?.is_mixed;
                let is_mixed = self.weights.as_deref().map_or(own, is_mixed);
                if is_mixed || self.skin.is_some() {
                    Form::Posed
                } else if self.extensions.0.instances.is_some() {
                    Form::Repeated
                } else {
                    Form::AsStored
                }
            }
        };
        Some(Node {
            name: name_of(&self.name),
            mesh,
            children: existing(&self.children, nodes)?,
            place: self.place()?,
            is_hidden: self.extensions.0.visibility.is_some_and(|v| !v.0.visible),
            form,
        })
    }

    /// The place in the node around it: a matrix, or a scale, a turn and a shift in this order
    fn place(&self) -> Option<Affine> {
        if let Some(n) = self.matrix {
            // with both, readers would disagree on where it stands
            if self.scale.is_some() || self.rotation.is_some() || self.translation.is_some() {
                return None;
            }
            // the last row says how things shrink with the distance, which no solid does
            if [n[3], n[7], n[11], n[15]] != [0.0, 0.0, 0.0, 1.0] {
                return None;
            }
            return Some(Affine {
                x: v3(n[0], n[1], n[2]),
                y: v3(n[4], n[5], n[6]),
                z: v3(n[8], n[9], n[10]),
                origin: v3(n[12], n[13], n[14]),
            });
        }
        let [x, y, z] = self.scale.unwrap_or([1.0; 3]);
        let mut place = Affine {
            x: v3(x, 0.0, 0.0),
            y: v3(0.0, y, 0.0),
            z: v3(0.0, 0.0, z),
            origin: ORIGIN,
        };
        if let Some(turn) = self.rotation {
            place = place.then(turned(turn)?);
        }
        if let Some([x, y, z]) = self.translation {
            place.origin = v3(x, y, z);
        }
        Some(place)
    }
}

/// The turn by a quaternion, which lists its real part last
fn turned(q: [f64; 4]) -> Option<Affine> {
    let size = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    // apps round, and anything else is no turn
    let is_turn = (size - 1.0).abs() <= 0.01;
    if !is_turn {
        return None;
    }
    let [x, y, z, w] = q.map(|n| n / size);
    Some(Affine {
        x: v3(
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + z * w),
            2.0 * (x * z - y * w),
        ),
        y: v3(
            2.0 * (x * y - z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + x * w),
        ),
        z: v3(
            2.0 * (x * z + y * w),
            2.0 * (y * z - x * w),
            1.0 - 2.0 * (x * x + y * y),
        ),
        origin: ORIGIN,
    })
}
