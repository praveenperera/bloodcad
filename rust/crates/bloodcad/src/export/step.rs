//! The finished object for CAD programs

use crate::fault::Result;
use crate::filament::Filament;
use crate::import::StepAssembly;
use crate::painted::Painted;
use crate::part::Body;
use crate::verify::Verified;

/// The shapes of a file, each once
#[derive(Default)]
struct Shapes(Vec<Painted>);

impl Shapes {
    /// The body in the color of its filament. Copies give the same value, which a STEP file then has
    /// once
    fn of(&mut self, body: &Body) -> Painted {
        let color = body.filament().map(Filament::color);
        let solid = body.solid().kernel();
        let is_copy = |p: &&Painted| p.color() == color && p.kernel().solid().is_same_as(solid);
        if let Some(known) = self.0.iter().find(is_copy) {
            return known.clone();
        }
        let plain = body.solid().painted();
        let made = match color {
            Some(color) => plain.with_color(color),
            None => plain,
        };
        self.0.push(made.clone());
        made
    }
}

impl Verified {
    /// The finished object for a CAD program: every part where it goes, with its name and the colors
    /// of its filaments. [`StepAssembly::write`] makes the file
    ///
    /// Each part lies in the file as it was modeled, with its place beside it. A part with several
    /// bodies is a group of them, and a split part comes as its pieces and loose pins. Parts with the
    /// same shape and color are in the file once, as copies with a name each. Refused while a part is
    /// missing that somebody made an exception for
    pub fn step_assembly(&self) -> Result<StepAssembly> {
        self.assembly.check_whole()?;
        let mut shapes = Shapes::default();
        let mut all = StepAssembly::new(self.design().name().as_str())?;
        for piece in &self.assembly.pieces {
            let (name, place) = (piece.name.as_str(), piece.options.place);
            all = if let [only] = &piece.modeled[..] {
                all.with_copies(name, shapes.of(only), [place])?
            } else {
                let mut group = StepAssembly::new(name)?;
                for body in &piece.modeled {
                    group = group.with(body.name().as_str(), shapes.of(body))?;
                }
                all.with_group(group, place)?
            };
        }
        Ok(all)
    }
}
