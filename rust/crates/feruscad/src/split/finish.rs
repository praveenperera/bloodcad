//! Adds the pieces and loose pins of a split part, with what has to hold for their joints

use std::sync::Arc;

use feruscad_kernel::{self as kernel, Table, v3};
use feruscad_units::{Area, Clearance, Length, Quantity, Volume};

use crate::fault::{InStep, Result};
use crate::item::{PartItem, Which};
use crate::part::{Body, Brim, PartOptions};
use crate::piece::{Piece, PieceSet};
use crate::place::Move;
use crate::point::Point3;
use crate::printer::Printer;
use crate::report::{Answer, Basis, Limits, Subject, Verdict};
use crate::require::{FitRule, GAP_WITHIN, GapLimits, PartFit, Sides};

use super::pins::{Pin, PinTool};
use super::tails::{Tail, TailTool};
use super::{Between, CellId, Cells, Cutter, Joints, Whole, told};

type Pieces = Table<CellId, Arc<kernel::Solid>>;

/// The most material in the way of a tail, in mm³
const MOST_IN_THE_WAY: f64 = 0.001;

/// What the parts of a split leave open while they are added
struct Finish<'a> {
    whole: &'a Whole<'a>,
    /// Without joints
    cells: &'a Cells,
    /// With joints
    pieces: &'a Pieces,
    items: Table<CellId, PartItem>,
    pins: usize,
    /// What of the whole is in no part so far
    left: f64,
    /// The empty space in all joints so far
    gaps: f64,
}

fn holds(it: bool, basis: Basis) -> Verdict {
    if it {
        Verdict::Holds(basis)
    } else {
        Verdict::Fails(basis)
    }
}

/// A volume as reports show it
fn settled(mm3: f64) -> Quantity {
    let near = (mm3 * 1e4).round() / 1e4;
    // no zero below zero
    Volume::mm3(near + 0.0).into()
}

impl Whole<'_> {
    /// Adds the pieces and pins as parts, with their checks
    ///
    /// The pins of a cut come right after the later one of its two pieces. So when a size adds a
    /// cut at the end, all parts before it keep their place in the list
    pub(super) fn finish(
        &self,
        cutters: &[Cutter],
        joints: &[Joints],
        cells: &Cells,
        pieces: &Pieces,
        printer: &Printer,
        set: &mut PieceSet,
    ) -> Result<()> {
        self.check_prints(pieces.len())?;
        let mut out = Finish {
            whole: self,
            cells,
            pieces,
            items: (1..=pieces.len())
                .map(|number| PartItem::numbered(self.name.clone(), Which::Piece(number)))
                .collect::<Result<_>>()?,
            pins: 0,
            left: self.solid.volume(),
            gaps: 0.0,
        };
        for id in pieces.ids() {
            let item = out.items[id].clone();
            let name = item.name();
            let body = Body::plain(name.clone(), pieces[id].clone(), self.filament.cloned());
            let options = self.options_of(id);
            let piece = Piece::new(item, &[body], &options, printer)
                .map_err(|e| e.about(format!("part {name}")))?;
            set.pieces.push(piece);
            out.left -= pieces[id].volume();
            for (cutter, joints) in cutters.iter().zip(joints) {
                match joints {
                    Joints::Flat => {}
                    Joints::Pins(tool, places) => {
                        out.add_pins(id, cutter, (tool, places), printer, set)?;
                    }
                    Joints::Tails(tool, places) => {
                        out.add_tails(id, cutter, tool, places, set)?;
                    }
                }
            }
        }
        // Booleans that lose material, or joints that are not where they were planned, show here
        let slack = 1e-6 * self.solid.volume() + 1e-3;
        let text = format!(
            "of the whole part is in none of its pieces or pins, and the gaps of the joints \
             account for {}",
            settled(out.gaps)
        );
        set.answers.push(Answer {
            parts: out.items.iter().map(PartItem::name).collect(),
            measured: Some(settled(out.left)),
            limits: Some(Limits::Between(
                settled(out.gaps - slack),
                settled(out.gaps + slack),
            )),
            ..Answer::new(
                Subject::Fill,
                holds((out.left - out.gaps).abs() <= slack, Basis::Exhaustive),
                text,
            )
        });
        Ok(())
    }
}

impl Finish<'_> {
    /// The fit of a pin between two objects
    fn pin_fit(
        tool: &PinTool,
        first: &PartItem,
        second: &PartItem,
        pull: Point3,
    ) -> Result<PartFit> {
        let rule = if tool.presses() {
            FitRule::Press {
                in_round_hole: tool.upright_holes,
                pull: if tool.pulls_press() {
                    pull
                } else {
                    Point3::ORIGIN
                },
            }
        } else {
            FitRule::Clearance {
                gap: tool.wanted,
                within: Clearance::new(Length::mm(GAP_WITHIN))?,
                pull,
                in_round_hole: tool.upright_holes,
                sides: Sides::Closest,
            }
        };
        Ok(PartFit {
            first: first.into(),
            second: second.into(),
            rule,
        })
    }

    fn add_pins(
        &mut self,
        id: CellId,
        cutter: &Cutter,
        (tool, places): (&PinTool, &[Pin]),
        printer: &Printer,
        set: &mut PieceSet,
    ) -> Result<()> {
        let step = cutter.step();
        let place = self.whole.options.place;
        let mut joined: Vec<Between> = Vec::new();
        for pin in places.iter().filter(|p| p.between.later() == id) {
            self.gaps += tool.space().step(&step)?;
            let (back, front) = (
                &self.items[pin.between.back],
                &self.items[pin.between.front],
            );
            if tool.is_fixed() {
                if !joined.contains(&pin.between) {
                    joined.push(pin.between);
                    // half out, the pins are still in their holes, and the faces are apart
                    let out = place.0.vector(cutter.frame.z) * (tool.depth() / 2.0);
                    let fit = Self::pin_fit(tool, back, front, out.into())?;
                    set.fits.push(fit);
                }
                continue;
            }
            let shape = tool.loose_pin(pin.at).step(&step)?;
            self.left -= shape.volume();
            self.pins += 1;
            let item = PartItem::numbered(self.whole.name.clone(), Which::Pin(self.pins))?;
            let own = self.whole.options;
            let options = PartOptions {
                print: Move(cutter.back),
                place,
                least_contact: Area::mm2(own.least_contact.in_mm2().min(tool.least_contact())),
                brim: own.brim.or(Some(Brim::Auto)),
                ..PartOptions::default()
            };
            let solid = shape.moved(cutter.frame).step(&step)?;
            let filament = self.whole.filament.cloned();
            let body = Body::plain(item.name(), Arc::new(solid), filament);
            for piece in [back, front] {
                let fit = Self::pin_fit(tool, piece, &item, Point3::ORIGIN)?;
                set.fits.push(fit);
            }
            set.pieces
                .push(Piece::new(item, &[body], &options, printer)?);
        }
        Ok(())
    }

    fn add_tails(
        &mut self,
        id: CellId,
        cutter: &Cutter,
        tool: &TailTool,
        places: &[Tail],
        set: &mut PieceSet,
    ) -> Result<()> {
        let step = cutter.step();
        for tail in places.iter().filter(|t| t.between.later() == id) {
            let Between { front, back } = tail.between;
            let within = |bar: std::result::Result<kernel::Solid, kernel::ShapeError>| {
                self.cells[back].solid.intersect(&bar?.moved(cutter.frame)?)
            };
            let bar = within(tool.tail(tail)).step(&step)?;
            let slot = within(tool.slot(tail)).step(&step)?;
            self.gaps += slot.volume() - bar.volume();
            let parts = vec![self.items[back].name(), self.items[front].name()];
            let place = Point3::from(cutter.frame.point(v3(tail.x, tail.end, 0.0)));

            // the whole pieces rest on each other, so only the tail shows the gap
            let open = self.pieces[back].gap_to(&bar).step(&step)?.unwrap_or(0.0);
            let limits = GapLimits::new(tool.gap(), 0.0, GAP_WITHIN)?;
            let (least, most) = (limits.least(), limits.most());
            let is_open = (least..=most).contains(&open);
            set.answers.push(Answer {
                parts: parts.clone(),
                measured: Some(told(open).into()),
                limits: Some(Limits::Between(
                    Length::mm(least).into(),
                    Length::mm(most).into(),
                )),
                place: Some(place),
                ..Answer::new(
                    Subject::Clearance,
                    holds(is_open, Basis::Bounded),
                    "gap around the tail in its slot".into(),
                )
            });

            let met = tool
                .in_the_way(cutter, places, tail, self.cells, self.pieces)
                .step(&step)?;
            set.answers.push(Answer {
                parts,
                measured: Some(settled(met)),
                limits: Some(Limits::AtMost(Volume::mm3(MOST_IN_THE_WAY).into())),
                place: Some(place),
                assumptions: vec!["it compares the swept tail profile with each piece in the way, with 0.01 mm of clearance".into()],
                ..Answer::new(
                    Subject::Slide,
                    holds(met <= MOST_IN_THE_WAY, Basis::Exhaustive),
                    "in the way of the tail when it slides in. Turn `slide` around, or use pins"
                        .into(),
                )
            });
        }
        Ok(())
    }
}
