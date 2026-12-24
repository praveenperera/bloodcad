//! Parts as they print, which is what files hold and checks look at

use std::sync::Arc;

use bloodcad_kernel::{self as kernel, Affine, ORIGIN, v3};

use crate::design::Design;
use crate::fault::{Fault, FaultCode, InStep, Result};
use crate::name::Name;
use crate::part::{Body, Make, Part, PartOptions};
use crate::printer::Printer;
use crate::report::{Answer, Subject, Verdict};
use crate::require::PartFit;
use crate::split::Whole;

/// One object on a plate, already turned the way it prints
///
/// A part without seams is one piece, and a split part gives one for each piece and each loose pin
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    /// The name in files and reports
    pub(crate) name: Name,
    /// What it is made of, each body lying the way it prints
    pub(crate) bodies: Vec<Body>,
    /// All bodies as one solid that lies on z = 0. Bodies that lie on each other are joined in it
    pub(crate) lying: Arc<kernel::Solid>,
    #[cfg_attr(not(test), expect(dead_code, reason = "the fits are not ported yet"))]
    /// The same solid where it goes in the finished object
    pub(crate) placed: Arc<kernel::Solid>,
    /// Takes `lying` to `placed`
    pub(crate) assemble: Affine,
    /// What its checks allow, and what the files ask of the slicer. `print` and `place` are done
    pub(crate) options: PartOptions,
}

/// Everything of a design that prints, with what the seams of split parts add to its checks
#[derive(Clone, Debug, Default)]
pub(crate) struct Assembly {
    /// In the order of the parts
    pub(crate) pieces: Vec<Piece>,
    /// The gaps in the joints between pieces
    pub(crate) fits: Vec<PartFit>,
    /// What only the maker of the joints can tell, such as whether material got lost
    pub(crate) answers: Vec<Answer>,
}

impl Piece {
    /// Lays a part on the bed and puts it in its place in the finished object
    pub(crate) fn new(name: Name, bodies: &[Body], options: &PartOptions) -> Result<Self> {
        // joined before any turn, after which faces in one plane would only nearly be so
        let model = joined(&name, bodies)?;
        let step = "print";
        let turned = model.moved(options.print.0).step(step)?;
        let drop = Affine::shift(v3(0.0, 0.0, -turned.bounds().low.z));
        let lay = |s: &kernel::Solid| s.moved(options.print.0)?.moved(drop);
        let to_bed = options.print.0.then(drop);
        Ok(Self {
            bodies: bodies
                .iter()
                .map(|b| Ok(b.with_solid(lay(b.solid().kernel()).step(step)?)))
                .collect::<Result<_>>()?,
            lying: Arc::new(turned.moved(drop).step(step)?),
            placed: Arc::new(model.moved(options.place.0).step("place")?),
            assemble: undone(to_bed).then(options.place.0),
            options: options.clone(),
            name,
        })
    }
}

/// The map back, for one that only turns and moves
pub(crate) fn undone(m: Affine) -> Affine {
    let back = Affine {
        x: v3(m.x.x, m.y.x, m.z.x),
        y: v3(m.x.y, m.y.y, m.z.y),
        z: v3(m.x.z, m.y.z, m.z.z),
        origin: ORIGIN,
    };
    Affine {
        origin: -back.vector(m.origin),
        ..back
    }
}

/// All bodies of a part as one solid. Bodies that lie on each other become one piece
fn joined(part: &Name, bodies: &[Body]) -> Result<Arc<kernel::Solid>> {
    let mut all: Vec<(Arc<kernel::Solid>, &Name)> = bodies
        .iter()
        .map(|b| (b.solid().0.clone(), b.name()))
        .collect();
    // two neighbors at a time, so that a large body does not take part in every step
    while all.len() > 1 {
        let mut next = Vec::with_capacity(all.len().div_ceil(2));
        for pair in all.chunks(2) {
            next.push(match pair {
                [(left, name), (right, other)] => {
                    let both = left.union(right).map_err(|e| {
                        let what = format!("bodies {name} and {other}, with those beside them");
                        Fault::of_shape(&what, e).about(format!("part {part}"))
                    })?;
                    (Arc::new(both), *name)
                }
                _ => pair[0].clone(),
            });
        }
        all = next;
    }
    let whole = all.pop().map(|(solid, _)| solid);
    whole.ok_or_else(|| {
        Fault::new(
            FaultCode::BadCount,
            format!("part {part}"),
            "a part has at least one body",
        )
    })
}

impl Part {
    /// The pieces of the part, for the printer of the design
    fn add_to(&self, printer: &Printer, assembly: &mut Assembly) -> Result<()> {
        match self.make() {
            Make::Bodies(bodies) => {
                let piece = Piece::new(self.name().clone(), bodies, self.options())?;
                assembly.pieces.push(piece);
                Ok(())
            }
            Make::Split {
                whole,
                seams,
                filament,
            } => {
                let whole = Whole {
                    name: self.name(),
                    solid: &whole.0,
                    filament: filament.as_ref(),
                    seams,
                    options: self.options(),
                };
                // nothing of a part that fails later may stay behind
                let mut own = Assembly::default();
                whole.split_into(printer, &mut own)?;
                assembly.pieces.extend(own.pieces);
                assembly.fits.extend(own.fits);
                assembly.answers.extend(own.answers);
                Ok(())
            }
        }
    }
}

impl Design {
    /// Lays every part on the bed, and cuts the split ones into their pieces
    ///
    /// A part that cannot be laid or cut is missing among the pieces, and an answer says why
    pub(crate) fn assembly(&self) -> Assembly {
        let mut out = Assembly::default();
        for part in &self.parts {
            if let Err(fault) = part.add_to(&self.printer, &mut out) {
                let verdict = match fault.code {
                    FaultCode::NotPorted => Verdict::NotSupported,
                    _ => Verdict::Fails,
                };
                out.answers.push(Answer {
                    parts: vec![part.name().clone()],
                    ..Answer::new(Subject::Pieces, verdict, fault.to_string())
                });
            }
        }
        out
    }
}
