//! The finished object for CAD programs

use crate::fault::Result;
use crate::filament::{Color, Filament};
use crate::import::StepAssembly;
use crate::painted::Painted;
use crate::part::Body;
use crate::piece::AssemblyPiece;
use crate::verify::Verified;

/// The shapes of a file, each once
#[derive(Default)]
struct Shapes(Vec<(Body, Option<Color>, Painted)>);

impl Shapes {
    /// The body in the colors of its filaments, or in `look` for one that nobody prints. Copies give the same value, which a STEP file then has
    /// once
    fn of(&mut self, body: &Body, look: Option<Color>) -> Painted {
        let is_same = |own: &Body, color| color == look && own.looks_like(body);
        if let Some((.., known)) = self.0.iter().find(|(own, color, _)| is_same(own, *color)) {
            return known.clone();
        }
        let made = match look.or(body.filament().map(Filament::color)) {
            Some(color) => body.colored(color).into(),
            None => body.solid().painted(),
        };
        self.0.push((body.clone(), look, made.clone()));
        made
    }
}

impl Verified {
    /// The finished object for a CAD program: every part where it goes, with its name and the colors
    /// of its filaments. [`StepAssembly::write`] makes the file
    ///
    /// Parts that nobody prints are there too, each in its own color. Each part lies in the file as it was modeled, with its place beside it. A part with several
    /// bodies is a group of them, and a split part comes as its pieces and loose pins. Parts with the
    /// same shape and color are in the file once, as copies with a name each. Refused while a part is
    /// missing that somebody made an exception for
    pub fn step_assembly(&self) -> Result<StepAssembly> {
        self.set.check_whole()?;
        let mut shapes = Shapes::default();
        let mut all = StepAssembly::new(self.design().name().as_str())?;
        for entry in self.set.assembly() {
            let piece = entry.piece();
            let look = match entry {
                AssemblyPiece::Printed(_) => None,
                AssemblyPiece::Reference(one) => Some(one.color),
            };
            let (name, place) = (piece.name.as_str(), piece.options.place);
            all = if let [only] = &piece.modeled[..] {
                all.with_copies(name, shapes.of(only, look), [place])?
            } else {
                let mut group = StepAssembly::new(name)?;
                for body in &piece.modeled {
                    group = group.with(body.name().as_str(), shapes.of(body, look))?;
                }
                all.with_group(group, place)?
            };
        }
        Ok(all)
    }
}
