//! Parts as they print, which is what files hold and checks look at

use std::sync::Arc;

use bloodcad_kernel::{self as kernel, Affine, ORIGIN, Painted, in_parallel, v3};

use bloodcad_units::Volume;

use crate::design::Design;
use crate::fault::{Fault, FaultCode, InStep, Result};
use crate::filament::{Color, Filament};
use crate::name::Name;
use crate::part::{Body, Make, Part, PartOptions};
use crate::plates::Plates;
use crate::point::Point3;
use crate::printer::Printer;
use crate::report::{Answer, Subject, Verdict};
use crate::require::PartFit;
use crate::split::Whole;

/// Bodies look like this when nobody said which color their filament has
pub(crate) const PLAIN_COLOR: Color = Color::rgb(154, 154, 154);

/// The colors of the filaments of a piece, or none where nobody chose one
#[derive(Clone, Debug)]
pub(crate) enum Colors {
    /// One for the whole piece
    One(Option<Color>),
    /// One for each triangle, in the order of [`Piece::lying`]
    Each(Arc<[Option<Color>]>),
}

/// One object on a plate, already turned the way it prints
///
/// A part without seams is one piece, and a split part gives one for each piece and each loose pin
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    /// The name in files and reports
    pub(crate) name: Name,
    /// What it is made of, each body where it was modeled. `place` of the options takes it to the
    /// finished object
    pub(crate) modeled: Vec<Body>,
    /// The same bodies, each lying the way it prints
    pub(crate) bodies: Vec<Body>,
    /// All bodies as one solid that lies on z = 0. Bodies that lie on each other are joined in it
    pub(crate) lying: Arc<kernel::Solid>,
    /// The same solid where it goes in the finished object
    pub(crate) placed: Arc<kernel::Solid>,
    /// What the triangles of both look like
    pub(crate) colors: Colors,
    /// Takes `lying` to `placed`
    pub(crate) assemble: Affine,
    /// What its checks allow, and what the files ask of the slicer. `print` and `place` are done
    pub(crate) options: PartOptions,
}

/// One object that prints: a whole part, or a piece or a loose pin of a split one
///
/// [`Verified::pieces`](crate::Verified::pieces) and [`Refused::pieces`](crate::Refused::pieces)
/// list them
#[derive(Clone, Debug, PartialEq)]
pub struct PrintedPiece {
    /// Its name in the files and the report
    pub name: Name,
    /// Its plate in the first export of a folder, from 1. None when the design has no layout, and the
    /// report says why
    pub plate: Option<usize>,
    /// The box around it the way it prints. The plate may turn it by a quarter
    pub size: Point3,
    /// The volume of its facets
    pub volume: Volume,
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

impl Assembly {
    /// The pieces with their plates, in the order of the parts
    pub(crate) fn printed(&self, plates: Option<&Plates>) -> Vec<PrintedPiece> {
        let mut found: Vec<Option<usize>> = vec![None; self.pieces.len()];
        for laid in plates.into_iter().flat_map(Plates::iter).flatten() {
            found[laid.piece] = Some(laid.spot.plate);
        }
        self.pieces
            .iter()
            .zip(found)
            .map(|(piece, plate)| PrintedPiece {
                name: piece.name.clone(),
                plate,
                size: piece.lying.bounds().size().into(),
                volume: Volume::mm3(piece.lying.volume()),
            })
            .collect()
    }
}

impl Piece {
    /// Lays a part on the bed and puts it in its place in the finished object
    pub(crate) fn new(name: Name, bodies: &[Body], options: &PartOptions) -> Result<Self> {
        // joined before any turn, after which faces in one plane would only nearly be so
        let (model, colors) = joined(&name, bodies)?;
        let step = "print";
        let turned = model.moved(options.print.0).step(step)?;
        let drop = Affine::shift(v3(0.0, 0.0, -turned.bounds().low.z));
        let lay = |s: &kernel::Solid| s.moved(options.print.0)?.moved(drop);
        let to_bed = options.print.0.then(drop);
        Ok(Self {
            modeled: bodies.to_vec(),
            bodies: bodies
                .iter()
                .map(|b| Ok(b.with_solid(lay(b.solid().kernel()).step(step)?)))
                .collect::<Result<_>>()?,
            lying: Arc::new(turned.moved(drop).step(step)?),
            placed: Arc::new(model.moved(options.place.0).step("place")?),
            colors,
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

/// All bodies of a part as one solid, with their colors. Bodies that lie on each other become one
/// piece
fn joined(part: &Name, bodies: &[Body]) -> Result<(Arc<kernel::Solid>, Colors)> {
    if let [only] = bodies {
        let color = only.filament().map(Filament::color);
        return Ok((only.solid().0.clone(), Colors::One(color)));
    }
    // a union gives a face without a color that of the other solid, so these get one that no
    // filament has
    let marker = unused_color(bodies);
    let mut all: Vec<(Painted, &Name)> = bodies
        .iter()
        .map(|b| {
            let color = b.filament().map_or(marker, Filament::color);
            let painted = b.solid().kernel().painted().with_color(color.into());
            (painted, b.name())
        })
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
                    (both, *name)
                }
                _ => pair[0].clone(),
            });
        }
        all = next;
    }
    let Some((whole, _)) = all.pop() else {
        let reason = "a part has at least one body";
        return Err(Fault::new(
            FaultCode::BadCount,
            format!("part {part}"),
            reason,
        ));
    };
    let colors = whole.triangle_colors();
    let colors = colors
        .iter()
        .map(|c| c.map(Color::from).filter(|c| *c != marker));
    Ok((
        Arc::new(whole.solid().clone()),
        Colors::Each(colors.collect()),
    ))
}

/// A color that none of the filaments has
fn unused_color(bodies: &[Body]) -> Color {
    let is_free = |c: &Color| {
        let mut used = bodies.iter().filter_map(Body::filament);
        *c != PLAIN_COLOR && !used.any(|f| f.color() == *c)
    };
    let mut colors = (0..=u8::MAX).map(|blue| Color {
        blue,
        ..PLAIN_COLOR
    });
    // a design has 32 slots at most, so one of 256 is free
    colors.find(is_free).unwrap_or(PLAIN_COLOR)
}

impl Assembly {
    /// The color of the filament in slot 1, which OrcaSlicer takes where nobody chose one
    pub(crate) fn first_color(&self) -> Option<Color> {
        let bodies = self.pieces.iter().flat_map(|p| &p.bodies);
        let mut filaments = bodies.filter_map(Body::filament);
        let first = filaments.find(|f| f.slot() == 1)?;
        Some(first.color())
    }
}

impl Part {
    /// All of its bodies together as modeled, before any cut into pieces
    pub(crate) fn whole(&self) -> Result<Arc<kernel::Solid>> {
        Ok(joined(self.name(), &self.bodies())?.0)
    }

    /// The same where it goes in the finished object
    pub(crate) fn placed_whole(&self) -> Result<Arc<kernel::Solid>> {
        let placed = self.whole()?.moved(self.options().place.0);
        Ok(Arc::new(placed.step("place")?))
    }

    /// The pieces of the part, for the printer of the design
    fn pieces(&self, printer: &Printer) -> Result<Assembly> {
        let mut out = Assembly::default();
        match self.make() {
            Make::Bodies(bodies) => {
                let piece = Piece::new(self.name().clone(), bodies, self.options())?;
                out.pieces.push(piece);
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
                whole.split_into(printer, &mut out)?;
            }
        }
        Ok(out)
    }
}

impl Design {
    /// Lays every part on the bed, and cuts the split ones into their pieces
    ///
    /// A part that cannot be laid or cut is missing among the pieces, and an answer says why
    pub(crate) fn assembly(&self) -> Assembly {
        let made = in_parallel(&self.parts, |part| {
            part.pieces(&self.printer).unwrap_or_else(|fault| Assembly {
                answers: vec![Answer {
                    parts: vec![part.name().clone()],
                    ..Answer::new(Subject::Pieces, Verdict::Fails, fault.to_string())
                }],
                ..Assembly::default()
            })
        });
        let mut all = Assembly::default();
        for one in made {
            all.pieces.extend(one.pieces);
            all.fits.extend(one.fits);
            all.answers.extend(one.answers);
        }
        all
    }
}
