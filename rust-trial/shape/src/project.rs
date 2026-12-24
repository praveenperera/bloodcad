//! `print/pose.blood` and `print/project.blood`: a part on a plate, only for parts of one body without a filament

use crate::mesh::{MAX_DISTANCE, Mesh};
use kernel::{Bounds, FileError, V3, v3};
use std::collections::HashSet;

const MAX_PARTS: usize = 1000;
const MAX_PLATES: usize = 36;
// room for the rounding in single precision files
const SLACK: f64 = 0.001;

/// A turn followed by a move, so a placed part keeps its size and is not mirrored
#[derive(Clone, Copy)]
pub struct Pose {
    x: V3,
    y: V3,
    z: V3,
    shift: V3,
}

/// Leaves a part where it is
pub const STILL: Pose = Pose {
    x: V3 { x: 1.0, y: 0.0, z: 0.0 },
    y: V3 { x: 0.0, y: 1.0, z: 0.0 },
    z: V3 { x: 0.0, y: 0.0, z: 1.0 },
    shift: V3 { x: 0.0, y: 0.0, z: 0.0 },
};

impl Pose {
    fn new(numbers: [f64; 12]) -> Result<Pose, FileError> {
        if numbers.iter().any(|n| !(n.abs() <= MAX_DISTANCE)) {
            return Err(FileError::BadPose);
        }
        let n = numbers.map(|n| (n * 1e12).round() / 1e12 + 0.0);
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-6;
        let p = Pose {
            x: v3(n[0], n[1], n[2]),
            y: v3(n[3], n[4], n[5]),
            z: v3(n[6], n[7], n[8]),
            shift: v3(n[9], n[10], n[11]),
        };
        let long = near(p.x.dot(p.x), 1.0) && near(p.y.dot(p.y), 1.0) && near(p.z.dot(p.z), 1.0);
        if !(long && near(p.x.dot(p.y), 0.0) && near(p.y.dot(p.z), 0.0) && near(p.x.cross(p.y).dot(p.z), 1.0)) {
            return Err(FileError::BadPose);
        }
        Ok(p)
    }
    pub fn moved(x: f64, y: f64, z: f64) -> Result<Pose, FileError> {
        Pose::new([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, x, y, z])
    }
    pub fn then(&self, next: &Pose) -> Result<Pose, FileError> {
        let (x, y, z) = (next.turned(self.x), next.turned(self.y), next.turned(self.z));
        let m = next.apply(self.shift);
        Pose::new([x.x, x.y, x.z, y.x, y.y, y.z, z.x, z.y, z.z, m.x, m.y, m.z])
    }
    fn turned(&self, v: V3) -> V3 {
        self.x.times(v.x).plus(self.y.times(v.y)).plus(self.z.times(v.z))
    }
    pub fn apply(&self, v: V3) -> V3 {
        self.turned(v).plus(self.shift)
    }
    pub fn numbers(&self) -> [f64; 12] {
        let [x, y, z, m] = [self.x, self.y, self.z, self.shift];
        [x.x, x.y, x.z, y.x, y.y, y.z, z.x, z.y, z.z, m.x, m.y, m.z]
    }
}

fn check_id(text: &str) -> Result<(), FileError> {
    let good = !text.is_empty()
        && text.len() <= 64
        && text.as_bytes()[0].is_ascii_lowercase()
        && !text.ends_with('-')
        && !text.contains("--")
        && text.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if good { Ok(()) } else { Err(FileError::BadName) }
}

pub struct Part {
    pub id: String,
    pub mesh: Mesh,
    pub on_plate: Pose,
    pub in_assembly: Pose,
}

impl Part {
    pub fn new(id: &str, mesh: Mesh, on_plate: Pose, in_assembly: Pose) -> Result<Part, FileError> {
        check_id(id)?;
        if mesh.bounds().low.z.abs() > SLACK {
            return Err(FileError::BadPose);
        }
        // measured on the points, since a turn too small to see still sinks one side of a wide part
        if mesh.points.iter().any(|&p| (on_plate.apply(p).z - p.z).abs() > SLACK) {
            return Err(FileError::BadPose);
        }
        Ok(Part { id: id.into(), mesh, on_plate, in_assembly })
    }
    pub fn placed_corners(&self, by: &Pose) -> Vec<V3> {
        self.mesh.points.iter().map(|&p| by.apply(p)).collect()
    }
}

pub struct Plate {
    pub name: String,
    pub parts: Vec<Part>,
}

impl Plate {
    pub fn new(name: &str, parts: Vec<Part>) -> Result<Plate, FileError> {
        if name.is_empty() || name.len() > 64 || name.bytes().any(|b| b < 0x20 || b == 0x7f) {
            return Err(FileError::BadName);
        }
        if parts.is_empty() {
            return Err(FileError::Empty);
        }
        Ok(Plate { name: name.into(), parts })
    }
}

#[derive(Clone, Copy)]
pub struct Bed {
    pub width: f64,
    pub depth: f64,
}

impl Bed {
    pub fn new(width: f64, depth: f64) -> Result<Bed, FileError> {
        if !(width > 0.0 && width <= MAX_DISTANCE && depth > 0.0 && depth <= MAX_DISTANCE) {
            return Err(FileError::BadBed);
        }
        Ok(Bed { width, depth })
    }
}

pub struct Project {
    pub id: String,
    pub bed: Bed,
    pub plates: Vec<Plate>,
}

impl Project {
    pub fn new(id: &str, bed: Bed, plates: Vec<Plate>) -> Result<Project, FileError> {
        check_id(id)?;
        if id == "assembly" || id.starts_with("plate-") {
            return Err(FileError::BadName);
        }
        if plates.is_empty() || plates.len() > MAX_PLATES {
            return Err(FileError::TooLarge);
        }
        let mut seen = HashSet::new();
        for part in plates.iter().flat_map(|p| &p.parts) {
            if !seen.insert(part.id.clone()) || seen.len() > MAX_PARTS {
                return Err(FileError::BadName);
            }
            let room = Bounds::of(&part.placed_corners(&part.on_plate));
            let over_x = room.high.x.max(-room.low.x) - bed.width / 2.0;
            let over_y = room.high.y.max(-room.low.y) - bed.depth / 2.0;
            if over_x.max(over_y) > SLACK {
                return Err(FileError::BadPose);
            }
        }
        Ok(Project { id: id.into(), bed, plates })
    }
}
