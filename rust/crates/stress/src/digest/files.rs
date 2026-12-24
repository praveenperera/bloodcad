//! Texts for what is read from files

use std::fmt::Write as _;

use bloodcad_files::{
    ColoredMesh, DxfOptions, FilePlace, FileUnit, ImportError, ImportErrorKind, PictureChannel,
    PictureError, StepFault, StepModel, SvgScale, read_dxf, read_glb, read_height_picture,
    read_obj, read_step, read_stl, read_svg, read_threemf,
};
use bloodcad_kernel::{
    Chain, Color, Drawing, FillRule, Id, Mesh, Tolerance, TrimmedError, TrimmedErrorKind,
};

use super::{Hash, curve_numbers, digest_drawing, digest_of};
use crate::written::Written;

impl Hash {
    fn add_text(&mut self, text: &str) {
        self.add(text.len() as u64);
        for b in text.bytes() {
            self.add(b.into());
        }
    }

    fn add_number(&mut self, x: f64) {
        // both zeros are the same place
        self.add((x + 0.0).to_bits());
    }

    fn add_mesh(&mut self, m: &Mesh) {
        self.add(m.points().len() as u64);
        self.add(m.triangles().len() as u64);
        for p in m.points() {
            for x in [p.x, p.y, p.z] {
                self.add_number(x);
            }
        }
        for c in m.triangles().iter().flatten() {
            self.add(c.row() as u64);
        }
    }

    fn add_color(&mut self, c: Option<Color>) {
        let word = |c: Color| {
            1 << 24 | u64::from(c.red) << 16 | u64::from(c.green) << 8 | u64::from(c.blue)
        };
        self.add(c.map_or(0, word));
    }

    fn add_colored(&mut self, m: &ColoredMesh) {
        self.add_mesh(m.mesh());
        for &c in m.colors() {
            self.add_color(c);
        }
    }

    fn add_chain(&mut self, c: &Chain) {
        let is_closed = matches!(c, Chain::Closed(_));
        self.add(is_closed.into());
        self.add(c.curves().len() as u64);
        for x in c.curves().iter().flat_map(|&c| curve_numbers(c)) {
            self.add_number(x);
        }
    }

    fn add_skipped(&mut self, all: &[(String, usize)]) {
        for (kind, count) in all {
            self.add_text(kind);
            self.add(*count as u64);
        }
    }
}

/// The word for a refusal, with its line where both engines tell it
fn reason(e: &ImportError, tells_lines: bool) -> String {
    let word = match e.kind {
        ImportErrorKind::Shape(e) => format!("Shape.{:?}", e.kind),
        kind => {
            let text = format!("{kind:?}");
            let end = text.find([' ', '(', '{']).unwrap_or(text.len());
            text[..end].to_owned()
        }
    };
    let has_line = matches!(
        e.kind,
        ImportErrorKind::Truncated
            | ImportErrorKind::BadNumber
            | ImportErrorKind::BadSyntax
            | ImportErrorKind::Missing
            | ImportErrorKind::BadUnit
            | ImportErrorKind::Unsupported
    );
    match e.place {
        Some(FilePlace::Line(n)) if has_line && tells_lines => format!("{word}:{n}"),
        Some(FilePlace::Entry(list, n)) if e.kind == ImportErrorKind::BadEntry => {
            format!("{word}:{list:?}:{n}")
        }
        _ => word,
    }
}

fn drawing(d: Result<Drawing, ImportError>) -> String {
    match d {
        Ok(d) => digest_drawing(&d),
        Err(e) => reason(&e, true),
    }
}

/// What is read from the file of a seed
pub fn digest_file(format: Written, seed: u64) -> String {
    let data = format.sample(seed).bytes;
    let read = match format {
        Written::Stl | Written::StlText => {
            read_stl(&data, FileUnit::Millimeter).map(|m| stated(1, |h| h.add_mesh(&m)))
        }
        Written::Obj => read_obj(&data, FileUnit::Millimeter).map(|all| {
            stated(all.len(), |h| {
                for p in &all {
                    h.add_text(&p.name);
                    h.add_mesh(&p.mesh);
                }
            })
        }),
        Written::Dxf => read_dxf(&data, &DxfOptions::default()).map(|file| {
            let read = stated(file.outlines.len(), |h| {
                for o in &file.outlines {
                    h.add_text(&o.layer);
                    h.add_number(o.height);
                    h.add_chain(&o.chain);
                }
                h.add_skipped(&file.skipped);
            });
            format!("{read} {}", drawing(file.drawing()))
        }),
        Written::Svg => read_svg(&data, SvgScale::FromFile).map(|file| {
            let read = stated(file.shapes.len(), |h| {
                for s in &file.shapes {
                    h.add_text(&s.id);
                    h.add((s.rule == FillRule::EvenOdd).into());
                    for c in &s.chains {
                        h.add_chain(c);
                    }
                }
                h.add_skipped(&file.skipped);
            });
            format!("{read} {}", drawing(file.drawing()))
        }),
        Written::Glb => read_glb(&data, FileUnit::Meter).map(|file| {
            stated(file.parts.len(), |h| {
                for p in &file.parts {
                    h.add_text(&p.name);
                    h.add_color(p.color);
                    h.add_colored(&p.mesh);
                }
                h.add(file.skipped as u64);
            })
        }),
        Written::ThreeMf => read_threemf(&data).map(|file| {
            stated(file.parts.len(), |h| {
                for p in &file.parts {
                    h.add_text(&p.name);
                    h.add_text(p.material.as_deref().unwrap_or(""));
                    h.add(p.object as u64);
                    h.add(p.slot.map_or(0, |s| s.get()).into());
                    h.add_color(p.color);
                    h.add_colored(&p.mesh);
                }
                h.add(file.skipped as u64);
            })
        }),
        Written::Picture => return picture(&data),
        Written::Step => read_step(&data, Tolerance::STANDARD).map(|m| bodies(&m)),
    };
    read.unwrap_or_else(|e| {
        reason(
            &e,
            format != Written::Glb || e.kind == ImportErrorKind::BadSyntax,
        )
    })
}

/// A count and a number for everything that `fill` adds
fn stated(count: usize, fill: impl FnOnce(&mut Hash)) -> String {
    let mut h = Hash::new();
    fill(&mut h);
    format!("{count}:{}", h.0)
}

fn picture(data: &[u8]) -> String {
    let mut out = String::new();
    // the height map of the other engine does not tell its numbers, so all channels say their size
    match read_height_picture(data, PictureChannel::Gray) {
        Ok(read) => write!(out, "{} x {}", read.columns(), read.rows().len()),
        Err(PictureError::NotGray { .. }) => write!(out, "NotGray"),
        Err(PictureError::Transparent { .. }) => write!(out, "Transparent"),
        Err(e) => write!(out, "{e:?}"),
    }
    .expect("a text takes everything");
    out
}

/// Every body of a STEP file on its own, so that a difference shows where it is
fn bodies(m: &StepModel) -> String {
    let mut out = vec![stated(m.bodies.len(), |h| {
        h.add_number(m.unit.unwrap_or(0.0))
    })];
    for b in &m.bodies {
        let about = stated(b.places.len(), |h| {
            h.add_text(&b.name);
            for x in b.places.iter().flat_map(|p| p.numbers()) {
                h.add_number(x);
            }
        });
        let span = stated(b.span.iter().count(), |h| {
            for p in b.span.iter().flat_map(|s| [s.low, s.high]) {
                for x in [p.x, p.y, p.z] {
                    h.add_number(x);
                }
            }
        });
        let shape = match &b.shape {
            Ok(shape) => {
                let more = stated(1, |h| {
                    h.add_color(shape.painted.color());
                    // the two engines measure from a ring in two ways, which differ in the last bit
                    h.add_number((shape.off * 1e9).round());
                });
                format!("{} {more}", digest_of(shape.painted.solid()))
            }
            Err(fault) => step_fault(fault),
        };
        out.push(format!("{about} {span} {shape}"));
    }
    out.join(" | ")
}

fn step_fault(fault: &StepFault) -> String {
    match fault {
        StepFault::Surface { kind, faces } => format!("Surface:{kind}:{faces}"),
        StepFault::Curve { kind } => format!("Curve:{kind}"),
        StepFault::Loose { kind } => format!("Loose:{kind}"),
        StepFault::Apart { .. } => "Apart".into(),
        StepFault::BadPlace => "BadPlace".into(),
        StepFault::Nested => "Nested".into(),
        StepFault::Broken(TrimmedError {
            kind: TrimmedErrorKind::Shape(kind),
            ..
        }) => format!("Broken.Shape.{kind:?}"),
        StepFault::Broken(e) => {
            let text = format!("{:?}", e.kind);
            let end = text.find([' ', '(', '{']).unwrap_or(text.len());
            format!("Broken.{}", &text[..end])
        }
        StepFault::Damaged(e) => format!("Damaged.{}", reason(e, true)),
    }
}
