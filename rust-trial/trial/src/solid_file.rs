//! Solids as exact 64-bit numbers, in the format of `probe/solid_file.blood`

use crate::error::Error;
use kernel::{Axis, Curve, FaceNumber, Faces, ShapeError, Solid, Surface, V2, V3, v2, v3};

/// Reads one number after the other
pub struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes }
    }
    pub fn is_done(&self) -> bool {
        self.bytes.is_empty()
    }
    pub fn whole(&mut self) -> Result<u64, Error> {
        let (first, rest) = self.bytes.split_first_chunk::<8>().ok_or(Error::Short)?;
        self.bytes = rest;
        Ok(u64::from_le_bytes(*first))
    }
    pub fn index(&mut self) -> Result<usize, Error> {
        Ok(self.whole()? as usize)
    }
    fn number(&mut self) -> Result<f64, Error> {
        Ok(f64::from_bits(self.whole()?))
    }
    fn flag(&mut self) -> Result<bool, Error> {
        Ok(self.whole()? == 1)
    }
    fn v3(&mut self) -> Result<V3, Error> {
        Ok(v3(self.number()?, self.number()?, self.number()?))
    }
    fn v2(&mut self) -> Result<V2, Error> {
        Ok(v2(self.number()?, self.number()?))
    }
    fn axis(&mut self) -> Result<Axis, Error> {
        Ok(Axis { through: self.v3()?, direction: self.v3()? })
    }

    fn curve(&mut self) -> Result<Curve, Error> {
        Ok(match self.whole()? {
            0 => Curve::Line { from: self.v2()?, to: self.v2()? },
            1 => Curve::Arc {
                from: self.v2()?,
                to: self.v2()?,
                center: self.v2()?,
                u: self.v2()?,
                v: self.v2()?,
                start: self.number()?,
                sweep: self.number()?,
            },
            2 => Curve::Bezier { from: self.v2()?, a: self.v2()?, b: self.v2()?, to: self.v2()? },
            tag => return Err(Error::UnknownTag(tag)),
        })
    }

    fn surface(&mut self) -> Result<Surface, Error> {
        Ok(match self.whole()? {
            0 => Surface::Flat { through: self.v3()?, outward: self.v3()? },
            1 => Surface::Cylinder { axis: self.axis()?, radius: self.number()?, hollow: self.flag()? },
            2 => Surface::Cone { axis: self.axis()?, degrees: self.number()?, hollow: self.flag()? },
            3 => Surface::Sphere { center: self.v3()?, radius: self.number()?, hollow: self.flag()? },
            4 => Surface::Torus {
                axis: self.axis()?,
                ring_radius: self.number()?,
                tube_radius: self.number()?,
                hollow: self.flag()?,
            },
            5 => Surface::Turned { axis: self.axis()?, curve: self.curve()?, off: self.number()? },
            6 => Surface::Free,
            7 => Surface::Unknown { degrees: self.number()?, within: self.number()?, flat: self.flag()? },
            tag => return Err(Error::UnknownTag(tag)),
        })
    }

    pub fn solid(&mut self) -> Result<Solid, Error> {
        let points_count = self.index()?;
        let sides = self.index()?;
        let faces = self.index()?;
        let at_rest = self.flag()?;
        let points = (0..points_count).map(|_| self.v3()).collect::<Result<Vec<V3>, Error>>()?;
        let corners = (0..sides).map(|_| self.index()).collect::<Result<Vec<usize>, Error>>()?;
        let pair = (0..sides).map(|_| self.index()).collect::<Result<Vec<usize>, Error>>()?;
        let of = (0..sides / 3)
            .map(|_| Ok(FaceNumber { index: self.index()? }))
            .collect::<Result<Vec<FaceNumber>, Error>>()?;
        let surfaces = (0..faces).map(|_| self.surface()).collect::<Result<Vec<Surface>, Error>>()?;
        let faces = Faces { of, surfaces, names: vec![], sides: None };
        Ok(Solid::from_sides(&points, &corners, pair, faces).with_rest(at_rest))
    }
}

/// Writes one number after the other
#[derive(Default)]
pub struct Writer {
    pub bytes: Vec<u8>,
}

impl Writer {
    pub fn whole(&mut self, x: u64) {
        self.bytes.extend_from_slice(&x.to_le_bytes());
    }
    fn number(&mut self, x: f64) {
        self.whole(x.to_bits());
    }
    fn flag(&mut self, x: bool) {
        self.whole(u64::from(x));
    }
    fn v3(&mut self, p: V3) {
        for x in [p.x, p.y, p.z] {
            self.number(x);
        }
    }
    fn v2(&mut self, p: V2) {
        for x in [p.x, p.y] {
            self.number(x);
        }
    }
    fn axis(&mut self, a: Axis) {
        self.v3(a.through);
        self.v3(a.direction);
    }

    fn curve(&mut self, c: Curve) {
        match c {
            Curve::Line { from, to } => {
                self.whole(0);
                for p in [from, to] {
                    self.v2(p);
                }
            }
            Curve::Arc { from, to, center, u, v, start, sweep } => {
                self.whole(1);
                for p in [from, to, center, u, v] {
                    self.v2(p);
                }
                self.number(start);
                self.number(sweep);
            }
            Curve::Bezier { from, a, b, to } => {
                self.whole(2);
                for p in [from, a, b, to] {
                    self.v2(p);
                }
            }
        }
    }

    fn surface(&mut self, s: Surface) {
        match s {
            Surface::Flat { through, outward } => {
                self.whole(0);
                self.v3(through);
                self.v3(outward);
            }
            Surface::Cylinder { axis, radius, hollow } => {
                self.whole(1);
                self.axis(axis);
                self.number(radius);
                self.flag(hollow);
            }
            Surface::Cone { axis, degrees, hollow } => {
                self.whole(2);
                self.axis(axis);
                self.number(degrees);
                self.flag(hollow);
            }
            Surface::Sphere { center, radius, hollow } => {
                self.whole(3);
                self.v3(center);
                self.number(radius);
                self.flag(hollow);
            }
            Surface::Torus { axis, ring_radius, tube_radius, hollow } => {
                self.whole(4);
                self.axis(axis);
                self.number(ring_radius);
                self.number(tube_radius);
                self.flag(hollow);
            }
            Surface::Turned { axis, curve, off } => {
                self.whole(5);
                self.axis(axis);
                self.curve(curve);
                self.number(off);
            }
            Surface::Free => self.whole(6),
            Surface::Unknown { degrees, within, flat } => {
                self.whole(7);
                self.number(degrees);
                self.number(within);
                self.flag(flat);
            }
        }
    }

    pub fn solid(&mut self, s: &Solid) {
        for n in [s.points().len(), s.corners().len(), s.faces().surfaces.len()] {
            self.whole(n as u64);
        }
        self.flag(s.is_at_rest());
        for &p in s.points() {
            self.v3(p);
        }
        for list in [s.corners(), s.pairs()] {
            for &i in list {
                self.whole(i as u64);
            }
        }
        for f in &s.faces().of {
            self.whole(f.index as u64);
        }
        for &f in &s.faces().surfaces {
            self.surface(f);
        }
    }

    /// What a Boolean gave: 0 and the solid, 1 for nothing, 2 for a refusal
    pub fn answer(&mut self, a: &Result<Solid, ShapeError>) {
        match a {
            Ok(s) => {
                self.whole(0);
                self.solid(s);
            }
            Err(ShapeError::Nothing) => self.whole(1),
            Err(ShapeError::Tangled) => self.whole(2),
        }
    }
}
