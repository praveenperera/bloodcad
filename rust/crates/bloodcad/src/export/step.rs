//! The finished object for CAD programs

use crate::fault::Result;
use crate::import::StepAssembly;
use crate::painted::Painted;
use crate::part::Body;
use crate::verify::Verified;

/// The shapes of a file, each once
#[derive(Default)]
struct Shapes(Vec<(Body, Painted)>);

impl Shapes {
    /// The body in the colors of its filaments. Copies give the same value, which a STEP file then has
    /// once
    fn of(&mut self, body: &Body) -> Painted {
        if let Some((_, known)) = self.0.iter().find(|(own, _)| own.looks_like(body)) {
            return known.clone();
        }
        let made = match body.filament() {
            Some(filament) => body.colored(filament.color()).into(),
            None => body.solid().painted(),
        };
        self.0.push((body.clone(), made.clone()));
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
        self.set.check_whole()?;
        let mut shapes = Shapes::default();
        let mut all = StepAssembly::new(self.design().name().as_str())?;
        for piece in &self.set.pieces {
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
