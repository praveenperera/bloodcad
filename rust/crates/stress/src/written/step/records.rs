//! The numbered records of a STEP file

use std::fmt::{Display, Write as _};

use bloodcad_kernel::{Affine, V3, v3};

use crate::dice::Dice;

/// The number of a record, which shows itself as a link
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Link(usize);

impl Display for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// A number the way the format wants it, with a point
pub(super) fn real(x: f64) -> String {
    let text = format!("{x:E}");
    match text.split_once('E') {
        Some((digits, power)) if !digits.contains('.') => format!("{digits}.E{power}"),
        _ => text,
    }
}

/// Things with commas between them, in brackets
pub(super) fn row<T: Display>(all: impl IntoIterator<Item = T>) -> String {
    let all: Vec<String> = all.into_iter().map(|one| one.to_string()).collect();
    format!("({})", all.join(","))
}

pub(super) fn flag(yes: bool) -> &'static str {
    if yes { ".T." } else { ".F." }
}

/// What the numbers of a list of shapes mean
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Units {
    /// Millimeters in one unit of length
    pub(super) scale: f64,
    /// The record that says so
    pub(super) context: Link,
}

/// The records of a file while it is written
#[derive(Default)]
pub(super) struct Records {
    all: Vec<String>,
}

impl Records {
    pub(super) fn add(&mut self, record: impl Into<String>) -> Link {
        self.all.push(record.into());
        Link(self.all.len())
    }

    pub(super) fn point(&mut self, units: Units, at: V3) -> Link {
        let row = row([at.x, at.y, at.z].map(|x| real(x / units.scale)));
        self.add(format!("CARTESIAN_POINT('',{row})"))
    }

    pub(super) fn direction(&mut self, way: V3) -> Link {
        let row = row([way.x, way.y, way.z].map(real));
        self.add(format!("DIRECTION('',{row})"))
    }

    /// A frame at a point, with its third axis along `z` and its first along `x`
    pub(super) fn frame(&mut self, units: Units, at: V3, z: V3, x: V3) -> Link {
        let (at, z, x) = (self.point(units, at), self.direction(z), self.direction(x));
        self.add(format!("AXIS2_PLACEMENT_3D('',{at},{z},{x})"))
    }

    /// The frame that a map moves the axes of the file to
    pub(super) fn frame_of(&mut self, units: Units, map: Affine) -> Link {
        self.frame(units, map.origin, map.z, map.x)
    }

    /// What a list of shapes counts in: a unit of its own for each call
    pub(super) fn some_units(&mut self, d: &mut Dice) -> Units {
        let metric = [
            ("$", 1000.0),
            (".CENTI.", 10.0),
            (".MICRO.", 0.001),
            (".MILLI.", 1.0),
        ];
        let (length, scale) = if d.one_in(4) {
            let (name, size) = [("INCH", 25.4), ("FOOT", 304.8)][d.row(2)];
            let millimeter = self.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
            let size_of = self.add(format!(
                "LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE({}),{millimeter})",
                real(size)
            ));
            let powers = self.add("DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.)");
            let unit = self.add(format!(
                "(CONVERSION_BASED_UNIT('{name}',{size_of})LENGTH_UNIT()NAMED_UNIT({powers}))"
            ));
            (unit, size)
        } else {
            let (prefix, size) = metric[d.row(8).min(3)];
            let unit = self.add(format!(
                "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT({prefix},.METRE.))"
            ));
            (unit, size)
        };
        let radian = self.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
        let context = self.add(format!(
            "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT(({length},{radian}))\
             REPRESENTATION_CONTEXT('',''))"
        ));
        Units { scale, context }
    }

    /// The whole file, with its records in any order and with blanks where the format has them
    pub(super) fn text(&self, d: &mut Dice) -> String {
        let mut order: Vec<usize> = (0..self.all.len()).collect();
        if d.one_in(3) {
            for i in (1..order.len()).rev() {
                order.swap(i, d.row(i + 1));
            }
        }
        let is_loose = d.one_in(4);
        let mut out = String::from(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\n\
             DATA;\n",
        );
        for i in order {
            let record = &self.all[i];
            if is_loose {
                let gap = ["\n  ", " ", " /* a ' in a note; */ ", "\r\n"][d.row(4)];
                let record = record.replace(",.", &format!(",{gap}."));
                writeln!(out, "#{} = {record} ;", i + 1)
            } else {
                writeln!(out, "#{}={record};", i + 1)
            }
            .expect("a text takes everything");
        }
        out + "ENDSEC;\nEND-ISO-10303-21;\n"
    }
}

/// The third axis
pub(super) const UP: V3 = v3(0.0, 0.0, 1.0);
