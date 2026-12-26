//! Parts as they print, which is what files hold and checks look at

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use feruscad_kernel::{self as kernel, Affine, ORIGIN, Painted, in_parallel, v3};
use feruscad_units::{Length, Volume};

use crate::design::Design;
use crate::fault::{Fault, FaultCode, FaultPlace, InStep, Result};
use crate::filament::{Color, Filament};
use crate::item::PartItem;
use crate::name::Name;
use crate::part::{Body, Brim, Part, PartOptions, Stock, Supports, check_bed};
use crate::plates::Plates;
use crate::point::Point3;
use crate::printer::Printer;
use crate::report::{Answer, Basis, Subject, Verdict};
use crate::require::PartFit;
use crate::text::{plain, size_text};
use crate::walls::{WALL_TIME, Walls};

/// The slot that OrcaSlicer takes for a body without a filament
const UNCHOSEN_SLOT: u32 = 1;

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
    /// Which object of which part of the design it is
    pub(crate) item: PartItem,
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
    /// Lifts or lowers it onto the bed after its turn
    drop: Affine,
    /// Takes `lying` to `placed`
    pub(crate) assemble: Affine,
    /// What its checks allow, and what the files ask of the slicer. `print` and `place` are done
    pub(crate) options: PartOptions,
    /// How it was before a relief, if it has one. All shapes above are the narrowed ones
    pub(crate) before: Option<Unrelieved>,
}

/// Deferred wall search for one printed piece, shared across clones
struct WallSearch {
    lying: Arc<kernel::Solid>,
    found: OnceLock<Walls>,
}

impl fmt::Debug for WallSearch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.found.get() {
            Some(walls) => walls.fmt(f),
            None => f.write_str("Unmeasured"),
        }
    }
}

/// One object that prints: a whole part, or a piece or a loose pin of a split one
///
/// [`Verified::pieces`](crate::Verified::pieces) and [`Refused::pieces`](crate::Refused::pieces)
/// list them
#[derive(Clone, Debug)]
#[non_exhaustive]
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
    /// The filament slots that it prints with, in order. A body without a filament counts as slot 1,
    /// which OrcaSlicer takes then
    pub slots: Vec<u32>,
    /// How much narrower its first layer is on each side, for a part with a relief that takes
    /// something away
    pub relief: Option<Length>,
    /// The supports that its files ask for. None leaves them to the settings of the slicer
    pub supports: Option<Supports>,
    /// The brim that its files ask for. None leaves it to the settings of the slicer
    pub brim: Option<Brim>,
    /// Whether the model settles how it prints where it hangs over: with supports, or with
    /// [`Supports::Off`] and a limit for its overhangs. `Off` alone only repeats what a slicer does anyway
    pub settles_supports: bool,
    /// Exact wall search, computed once on demand under its own non-fatal time limit
    walls: Arc<WallSearch>,
}

impl PrintedPiece {
    /// Its thinnest wall and a sharp edge, from the exact search of the kernel. For a piece with a
    /// relief they are about its shape without that, since the step around the first layer is no
    /// wall
    ///
    /// Computed once on demand under an inner time limit so an early wall search yields
    /// [`Walls::NotKnown`] without refusing a verified design. An outer budget's deadline or stop
    /// signal still stops the search promptly and is never cached
    pub fn walls(&self) -> &Walls {
        self.walls_within(WALL_TIME)
    }

    /// Computes and caches the wall summary under a chosen inner time limit unless an outer budget
    /// stopped the search
    pub(crate) fn walls_within(&self, time: Duration) -> &Walls {
        if let Some(found) = self.walls.found.get() {
            return found;
        }
        match Walls::of_within(&self.walls.lying, time) {
            Ok(found) => self.walls.found.get_or_init(|| found),
            Err(limit) if kernel::check_budget().is_ok() => {
                self.walls.found.get_or_init(|| Walls::not_known(limit))
            }
            Err(limit) => Walls::from_limit(limit),
        }
    }
}

impl PartialEq for PrintedPiece {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.plate == other.plate
            && self.size == other.size
            && self.volume == other.volume
            && self.slots == other.slots
            && self.relief == other.relief
            && self.supports == other.supports
            && self.brim == other.brim
            && self.settles_supports == other.settles_supports
            && self.walls() == other.walls()
    }
}

/// Measures the walls of every piece in parallel before writing a report
pub(crate) fn measure_walls(pieces: &[PrintedPiece]) {
    in_parallel(pieces, |piece| {
        piece.walls();
    });
}

/// A line for a person, with all but the name in it when nothing was asked of the slicer
impl fmt::Display for PrintedPiece {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let size = size_text(self.size.into());
        write!(f, "{}: {size}, {:.1} mm3", self.name, self.volume.in_mm3())?;
        if let Some(plate) = self.plate {
            write!(f, ", plate {plate}")?;
        }
        let slots: Vec<String> = self.slots.iter().map(ToString::to_string).collect();
        write!(f, ", filament {}", slots.join(" and "))?;
        if let Some(relief) = self.relief {
            let width = plain(relief.in_mm());
            write!(f, ", first layer {width} mm narrower on each side")?;
        }
        match self.supports {
            None => {}
            Some(Supports::Everywhere) => f.write_str(", supports everywhere")?,
            Some(Supports::FromBed) => f.write_str(", supports from the bed")?,
            Some(Supports::Off) => f.write_str(", supports off")?,
        }
        match self.brim {
            None => {}
            Some(Brim::Auto) => f.write_str(", automatic brim")?,
            Some(Brim::Width(wide)) => write!(f, ", brim {} mm wide", plain(wide.in_mm()))?,
            Some(Brim::Off) => f.write_str(", brim off")?,
        }
        let of = if self.relief.is_some() {
            "without the narrower first layer, "
        } else {
            ""
        };
        write!(f, ", {of}{}", self.walls())
    }
}

/// A part that nobody prints. It never lies on a bed, so `lying` of its piece is where it goes in the
/// finished object
#[derive(Clone, Debug)]
pub(crate) struct Bought {
    pub(crate) piece: Piece,
    /// What all of it looks like
    pub(crate) color: Color,
}

/// Everything of a design, with what the seams of split parts add to its checks
#[derive(Clone, Debug, Default)]
pub(crate) struct PieceSet {
    /// What prints, in the order of the parts
    pub(crate) pieces: Vec<Piece>,
    /// The parts that nobody prints, in their order. They are apart from the pieces, so nothing about
    /// plates or printing ever sees them
    pub(crate) references: Vec<Bought>,
    /// The gaps in the joints between pieces
    pub(crate) fits: Vec<PartFit>,
    /// What only the maker of the joints can tell, such as whether material got lost
    pub(crate) answers: Vec<Answer>,
}

/// One entry in the finished assembly, in manifest coordinates
#[derive(Clone, Copy)]
pub(crate) enum AssemblyPiece<'a> {
    Printed(&'a Piece),
    Reference(&'a Bought),
}

impl<'a> AssemblyPiece<'a> {
    pub(crate) fn piece(self) -> &'a Piece {
        match self {
            Self::Printed(piece) => piece,
            Self::Reference(one) => &one.piece,
        }
    }
}

/// The viewer numbers pieces, but a motion names their parent part
pub(crate) struct Scene<'a> {
    pub(crate) entries: Vec<AssemblyPiece<'a>>,
    indices: HashMap<&'a str, Vec<usize>>,
}

impl Scene<'_> {
    pub(crate) fn indices(&self, part: &str) -> Vec<usize> {
        self.indices.get(part).cloned().unwrap_or_default()
    }
}

impl PieceSet {
    pub(crate) fn printed_pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// The printed prefix preserves the indices used on the plates
    pub(crate) fn assembly(&self) -> impl Iterator<Item = AssemblyPiece<'_>> + Clone {
        self.printed_pieces()
            .iter()
            .map(AssemblyPiece::Printed)
            .chain(self.references.iter().map(AssemblyPiece::Reference))
    }

    pub(crate) fn finished(&self) -> impl Iterator<Item = &Piece> + Clone {
        self.assembly().map(AssemblyPiece::piece)
    }

    pub(crate) fn scene(&self) -> Scene<'_> {
        let entries: Vec<_> = self.assembly().collect();
        let mut indices = HashMap::<_, Vec<_>>::new();
        for (index, entry) in entries.iter().enumerate() {
            indices
                .entry(entry.piece().item.part().as_str())
                .or_default()
                .push(index);
        }
        Scene { entries, indices }
    }

    /// The pieces with their plates and what else a person wants to know, in the order of the parts
    ///
    /// Does not search walls here; each piece measures its walls once on demand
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
                slots: piece.slots(),
                relief: piece.before.as_ref().map(|b| b.width),
                supports: piece.options.supports,
                brim: piece.options.brim,
                settles_supports: piece.options.settles_supports(),
                walls: Arc::new(WallSearch {
                    lying: Arc::clone(piece.without_step_arc()),
                    found: OnceLock::new(),
                }),
            })
            .collect()
    }
}

/// A piece before its first layer got narrower
#[derive(Clone, Debug)]
pub(crate) struct Unrelieved {
    /// The way it prints, on z = 0
    pub(crate) lying: Arc<kernel::Solid>,
    /// Its bodies before the relief, each lying the way it prints
    pub(crate) bodies: Vec<Body>,
    /// How much narrower the first layer is now on each side
    pub(crate) width: Length,
}

impl Piece {
    /// Lays a part, or a piece of one, on the bed and puts it in its place in the finished object
    ///
    /// A relief narrows its first layer, so that everything after this is about what prints
    pub(crate) fn new(
        item: PartItem,
        bodies: &[Body],
        options: &PartOptions,
        printer: &Printer,
    ) -> Result<Self> {
        check_bed(&item.name(), bodies, options)?;
        let whole = Self::laid(item, bodies, options, None)?;
        let Some(step) = options.relief.and_then(|relief| relief.step(printer)) else {
            return Ok(whole);
        };
        let back = undone(options.print.0.then(whole.drop));
        let at_part = |e: Fault| {
            e.moved(|p| back.point(p))
                .about(format!("part {}", whole.name))
        };
        let tool = step.tool(&whole.lying).map_err(at_part)?;
        // cut before the turn too, and for the same reason
        let tool = tool.moved(back).step("relief")?;
        let narrow = |b: &Body| {
            b.without(&tool).map_err(|e| {
                let what = format!("part {}, body {}, relief", whole.name, b.name());
                Fault::of_shape(&what, e)
            })
        };
        let bodies: Vec<Body> = bodies.iter().map(narrow).collect::<Result<_>>()?;
        let narrowed = Self::laid(whole.item, &bodies, options, Some(whole.drop))?;
        Ok(Self {
            before: Some(Unrelieved {
                lying: whole.lying,
                bodies: whole.bodies,
                width: step.width(),
            }),
            ..narrowed
        })
    }

    /// The same as it was modeled. Without a `drop`, its lowest point goes to the bed
    fn laid(
        item: PartItem,
        bodies: &[Body],
        options: &PartOptions,
        drop: Option<Affine>,
    ) -> Result<Self> {
        let name = item.name();
        // joined before any turn, after which faces in one plane would only nearly be so
        let (model, colors) = joined(&name, bodies)?;
        let step = "print";
        let turned = model.moved(options.print.0).step(step)?;
        let drop = drop.unwrap_or_else(|| drop_of(&turned));
        let lay = |b: &Body| b.moved(options.print.0)?.moved(drop);
        let to_bed = options.print.0.then(drop);
        Ok(Self {
            modeled: bodies.to_vec(),
            bodies: bodies
                .iter()
                .map(|b| lay(b).step(step))
                .collect::<Result<_>>()?,
            lying: Arc::new(turned.moved(drop).step(step)?),
            placed: Arc::new(model.moved(options.place.0).step("place")?),
            colors,
            drop,
            assemble: undone(to_bed).then(options.place.0),
            before: None,
            options: options.clone(),
            item,
            name,
        })
    }

    /// A part that nobody prints, which has one color
    fn of_reference(part: &Part, color: Color) -> Result<Self> {
        let (item, modeled) = (PartItem::from(part), part.bodies());
        let name = item.name();
        let (model, _) = joined(&name, &modeled)?;
        let (place, step) = (part.place().0, "place");
        let placed = Arc::new(model.moved(place).step(step)?);
        Ok(Self {
            bodies: modeled
                .iter()
                .map(|b| b.moved(place).step(step))
                .collect::<Result<_>>()?,
            modeled,
            lying: Arc::clone(&placed),
            placed,
            colors: Colors::One(Some(color)),
            drop: Affine::IDENTITY,
            assemble: Affine::IDENTITY,
            options: PartOptions {
                place: part.place(),
                ..PartOptions::default()
            },
            before: None,
            item,
            name,
        })
    }

    /// How much more its bodies have one by one than together, in mm³, as those of a part that nobody
    /// prints may be in each other
    pub(crate) fn shared_volume(&self) -> f64 {
        match &self.bodies[..] {
            [_] => 0.0,
            all => all.iter().map(|b| b.solid().0.volume()).sum::<f64>() - self.placed.volume(),
        }
    }

    /// The filament slots of its bodies, each once and in order
    fn slots(&self) -> Vec<u32> {
        let mut slots = BTreeSet::new();
        for body in &self.bodies {
            let used = body.filaments();
            if used.is_empty() {
                slots.insert(UNCHOSEN_SLOT);
            } else {
                slots.extend(used.into_iter().map(Filament::slot));
            }
        }
        slots.into_iter().collect()
    }

    /// The piece the way it prints, without the step of a relief
    ///
    /// The first layer spreads over that step again, so nothing hangs there. All other questions are
    /// for `lying`
    pub(crate) fn without_step(&self) -> &kernel::Solid {
        self.without_step_arc()
    }

    fn without_step_arc(&self) -> &Arc<kernel::Solid> {
        self.before.as_ref().map_or(&self.lying, |b| &b.lying)
    }
}

/// Lifts or lowers a turned solid until its lowest point is on the bed
fn drop_of(turned: &kernel::Solid) -> Affine {
    Affine::shift(v3(0.0, 0.0, -turned.bounds().low.z))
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
        return Ok((only.solid().0.clone(), only.colors()));
    }
    // a union gives a face without a color that of the other solid, so these get one that no
    // filament has
    let marker = unused_color(bodies);
    let mut all: Vec<(Painted, &Name)> = bodies
        .iter()
        .map(|b| (b.colored(marker), b.name()))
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
        let mut used = bodies.iter().flat_map(Body::filaments);
        *c != PLAIN_COLOR && !used.any(|f| f.color() == *c)
    };
    let mut colors = (0..=u8::MAX).map(|blue| Color {
        blue,
        ..PLAIN_COLOR
    });
    // a design has 32 slots at most, so one of 256 is free
    colors.find(is_free).unwrap_or(PLAIN_COLOR)
}

impl PieceSet {
    /// How much material the reliefs of a part take away. None while nobody knows, since the part could
    /// not be laid on the bed or narrowed
    pub(crate) fn taken_by_relief(&self, part: &Part) -> Option<Volume> {
        let has_relief = match part.stock() {
            Stock::Printed(own) => own.options.relief.is_some(),
            Stock::Reference(_) => false,
        };
        if !has_relief {
            return Some(Volume::ZERO);
        }
        let own: Vec<&Piece> = self
            .pieces
            .iter()
            .filter(|p| p.item.part() == part.name())
            .collect();
        let taken = |p: &&Piece| p.without_step().volume() - p.lying.volume();
        (!own.is_empty()).then(|| Volume::mm3(own.iter().map(taken).sum()))
    }

    /// The color of the filament in slot 1, which OrcaSlicer takes where nobody chose one
    pub(crate) fn first_color(&self) -> Option<Color> {
        let bodies = self.pieces.iter().flat_map(|p| &p.bodies);
        let mut filaments = bodies.flat_map(Body::filaments);
        let first = filaments.find(|f| f.slot() == 1)?;
        Some(first.color())
    }
}

impl Part {
    /// Its bodies where they go in the finished object. Those that lie on each other are one
    pub(crate) fn placed_bodies(&self) -> Result<Vec<kernel::Solid>> {
        let subject = format!("part {}", self.name());
        if self.cut().is_some() {
            let reason = "it is cut into pieces, and no check looks at a fit with a body of it";
            return Err(Fault::new(FaultCode::BadOptions, subject, reason));
        }
        let (whole, _) = joined(self.name(), &self.bodies())?;
        let placed = whole.moved(self.place().0).step(&subject)?;
        placed.bodies().step(&subject)
    }

    /// All of its bodies together as modeled, before any cut into pieces
    pub(crate) fn whole(&self) -> Result<Arc<kernel::Solid>> {
        Ok(joined(self.name(), &self.bodies())?.0)
    }

    /// What lays all of it on the bed, before any cut into pieces
    pub(crate) fn way_to_bed(&self) -> Result<Affine> {
        let turn = self.printed("print")?.options.print.0;
        let turned = self.whole()?.moved(turn).step("print")?;
        Ok(turn.then(drop_of(&turned)))
    }

    /// The same where it goes in the finished object
    pub(crate) fn placed_whole(&self) -> Result<Arc<kernel::Solid>> {
        let placed = self.whole()?.moved(self.place().0);
        Ok(Arc::new(placed.step("place")?))
    }

    /// The pieces of the part, for the printer of the design
    pub(crate) fn pieces(&self, printer: &Printer) -> Result<PieceSet> {
        let mut out = PieceSet::default();
        match (self.stock(), self.cut()) {
            (Stock::Reference(own), _) => {
                let color = own.color();
                let piece = Piece::of_reference(self, color)?;
                out.references.push(Bought { piece, color });
            }
            (Stock::Printed(_), Some(whole)) => whole.split_into(printer, &mut out)?,
            (Stock::Printed(own), None) => {
                let piece = Piece::new(self.into(), &self.bodies(), &own.options, printer)?;
                out.pieces.push(piece);
            }
        }
        Ok(out)
    }
}

impl Design {
    /// Lays every part that prints on the bed, and cuts the split ones into their pieces. The others go
    /// to their places in the finished object
    ///
    /// A part that cannot be laid, cut or placed is missing in it, and an answer says why
    pub(crate) fn piece_set(&self) -> PieceSet {
        let made = in_parallel(&self.parts, |part| {
            part.pieces(&self.printer).unwrap_or_else(|fault| PieceSet {
                answers: vec![Answer {
                    parts: vec![part.name().clone()],
                    place: match fault.place {
                        Some(FaultPlace::Space(at)) => Some(at),
                        Some(FaultPlace::Drawing(_)) | None => None,
                    },
                    ..Answer::new(
                        Subject::Pieces,
                        match fault.code {
                            FaultCode::OverBudget | FaultCode::Unclear | FaultCode::Tangled => {
                                Verdict::NotClear
                            }
                            FaultCode::NoRoom => Verdict::Fails(Basis::Sampled),
                            _ => Verdict::Fails(Basis::Exhaustive),
                        },
                        fault.to_string(),
                    )
                }],
                ..PieceSet::default()
            })
        });
        let mut all = PieceSet::default();
        for one in made {
            all.pieces.extend(one.pieces);
            all.references.extend(one.references);
            all.fits.extend(one.fits);
            all.answers.extend(one.answers);
        }
        all
    }
}
