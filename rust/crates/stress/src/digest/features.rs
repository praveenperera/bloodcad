//! The features of a solid with their rows, places and words

use bloodcad_kernel::{Feature, FeatureKind, HoleEnd, Id, OutlineShape, RoundRow, RowEnd, Solid};

use super::Hash;
use super::parts::error;
use crate::cases::{Case, Family};
use crate::machined::{Machined, MachinedPart};

impl Hash {
    fn hole_end(&mut self, e: HoleEnd) {
        let (kind, sizes) = match e {
            HoleEnd::Open => (1, [0.0; 2]),
            HoleEnd::Counterbore { radius, depth } => (2, [radius, depth]),
            HoleEnd::Countersink { radius, degrees } => (3, [radius, degrees]),
            HoleEnd::Flat => (4, [0.0; 2]),
            HoleEnd::Pointed { degrees } => (5, [degrees, 0.0]),
            HoleEnd::Ball => (6, [0.0; 2]),
            HoleEnd::Narrower { radius, open } => (7, [radius, f64::from(u8::from(open))]),
            HoleEnd::Closed => (8, [0.0; 2]),
        };
        self.add(kind);
        self.sizes(sizes);
    }

    fn sizes(&mut self, sizes: impl IntoIterator<Item = f64>) {
        for x in sizes {
            self.number(x);
        }
    }

    fn outline(&mut self, shape: OutlineShape) {
        let (kind, sizes) = match shape {
            OutlineShape::Regular { sides, across } => (sides, [across, 0.0]),
            OutlineShape::Rectangle { width, length } => (100, [width, length]),
            OutlineShape::Other {
                sides,
                width,
                length,
            } => (200 + sides, [width, length]),
        };
        self.add(kind as u64);
        self.sizes(sizes);
    }

    fn kind(&mut self, kind: FeatureKind) {
        match kind {
            FeatureKind::Hole {
                radius,
                depth,
                mouth,
                floor,
            } => {
                self.sizes([radius, depth]);
                self.hole_end(mouth);
                self.hole_end(floor);
            }
            FeatureKind::Boss { radius, height } => self.sizes([radius, height]),
            FeatureKind::Slot {
                width,
                length,
                depth,
                through,
                open,
            } => {
                self.sizes([width, length, depth]);
                self.add(through.into());
                self.add(open.into());
            }
            FeatureKind::Pocket {
                shape,
                depth,
                through,
            } => {
                self.outline(shape);
                self.number(depth);
                self.add(through.into());
            }
            FeatureKind::Post { shape, height } => {
                self.outline(shape);
                self.number(height);
            }
            FeatureKind::Round {
                radius,
                inner,
                length,
            } => {
                self.sizes([radius, length]);
                self.add(inner.into());
            }
            FeatureKind::Chamfer {
                width,
                inner,
                length,
            } => {
                self.sizes([width, length]);
                self.add(inner.into());
            }
            FeatureKind::Cone {
                from,
                to,
                height,
                around,
                hollow,
            } => {
                self.sizes([from, to, height, around]);
                self.add(hollow.into());
            }
            FeatureKind::Ball { radius, hollow } => {
                self.number(radius);
                self.add(hollow.into());
            }
            FeatureKind::Ring {
                ring_radius,
                tube_radius,
                hollow,
            } => {
                self.sizes([ring_radius, tube_radius]);
                self.add(hollow.into());
            }
            FeatureKind::Arc {
                radius,
                degrees,
                height,
                hollow,
            } => {
                self.sizes([radius, degrees, height]);
                self.add(hollow.into());
            }
        }
    }

    fn row(&mut self, r: &RoundRow) {
        self.place(r.at);
        self.place(r.axis.vector());
        self.add(r.hollow.into());
        for s in &r.steps {
            self.sizes([s.from, s.to, s.length]);
        }
        for e in r.ends {
            self.add(match e {
                RowEnd::Level => 1,
                RowEnd::Sloped => 2,
                RowEnd::Uneven => 3,
            });
        }
        self.number(r.around);
        self.place(r.open.map_or_else(Default::default, |d| d.vector()));
        self.number(r.core.unwrap_or(-1.0));
        if let Some(long) = r.long {
            self.number(long.length);
            self.place(long.along.vector());
        }
        for &i in &r.features {
            self.add(i as u64);
        }
    }

    fn feature(&mut self, f: &Feature) {
        self.kind(f.kind());
        self.place(f.at());
        if let Some(d) = f.axis() {
            self.place(d.vector());
        }
        for k in f.triangles() {
            self.add(k.row() as u64);
        }
        if let Some(r) = f.row() {
            self.row(r);
        }
    }
}

/// Each feature in words, with a number that changes with any bit of it
pub(super) fn digest_solid(s: &Solid) -> String {
    let t = match s.topology() {
        Ok(t) => t,
        Err(e) => return error(e.kind),
    };
    let found = t.features();
    let mut out = vec![format!("{}", found.len())];
    for f in &found {
        let mut h = Hash::new();
        h.feature(f);
        match t.flats_on(f) {
            Ok(flats) => {
                for x in flats {
                    h.sizes([x.off, x.from, x.to, x.width]);
                    h.place(x.toward.vector());
                    h.add(x.whole.into());
                }
            }
            Err(e) => return error(e.kind),
        }
        out.push(format!("{f} {}", h.done("", 0)));
    }
    out.join(" | ")
}

/// The features of both solids of a case, and of what the Booleans make of them
pub fn digest_features(family: Family, seed: u64) -> String {
    let Ok(Case { p, q, .. }) = Case::build(family, seed) else {
        return "unbuilt".into();
    };
    let mut out = vec![
        format!("p {}", digest_solid(&p)),
        format!("q {}", digest_solid(&q)),
    ];
    for (n, made) in [
        ("union", p.union(&q)),
        ("cut", p.cut(&q)),
        ("intersect", p.intersect(&q)),
    ] {
        out.push(match made {
            Ok(s) => format!("{n} {}", digest_solid(&s)),
            Err(e) => format!("{n} ShapeError.{:?}", e.kind),
        });
    }
    out.join(" # ")
}

/// The features of a part as a workshop makes them
pub fn digest_machined(family: Machined, seed: u64) -> String {
    match MachinedPart::build(family, seed) {
        Ok(MachinedPart { solid, refused }) => {
            let bits = super::digest_of(&solid);
            format!("{refused} refused, {bits} {}", digest_solid(&solid))
        }
        Err(e) => format!("ShapeError.{:?}", e.kind),
    }
}
