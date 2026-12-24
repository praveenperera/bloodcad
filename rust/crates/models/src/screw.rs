//! A screw with a hexagon head, and its nut

use bloodcad::{
    Clearance, Design, Length, Loop, Part, PartFit, Printer, Result, Solid, ThreadOptions,
    ThreadSize, mm,
};

use crate::{Inputs, Model};

/// A screw with a hexagon head, and its nut
#[derive(Clone, Copy, Debug)]
pub struct Screw {
    /// Across the thread, such as 12 mm for M12
    pub diameter: Length,
    /// How far a turn goes up
    pub pitch: Length,
    /// Below the head
    pub length: Length,
    /// Between the crest of one thread and the groove of the other
    pub clearance: Length,
}

/// How much of the gap between the flanks the facets of the threads may take, in mm
const FACETS: f64 = 0.05;

impl Screw {
    fn thread(&self, length: Length) -> ThreadSize {
        ThreadSize {
            diameter: self.diameter,
            pitch: self.pitch,
            length,
            clearance: self.clearance,
        }
    }
}

fn hexagon(across: Length, height: Length) -> Result<Solid> {
    Loop::regular(6, across)?.drawing().extrude(height)
}

impl Model for Screw {
    const NAME: &str = "screw";

    fn read(inputs: &mut Inputs) -> Result<Self> {
        Ok(Self {
            diameter: inputs.length("diameter", mm(12.0), mm(8.0)..=mm(20.0))?,
            pitch: inputs.length("pitch", mm(1.75), mm(1.5)..=mm(3.0))?,
            length: inputs.length("length", mm(30.0), mm(25.0)..=mm(100.0))?,
            clearance: inputs.length("clearance", mm(0.4), mm(0.3)..=mm(0.8))?,
        })
    }

    fn build(&self, printer: &Printer) -> Result<Design> {
        let across = 1.6 * self.diameter;
        let top = 0.65 * self.diameter;
        let head = hexagon(across, top)?;
        let up = |height| (Length::ZERO, Length::ZERO, height);
        let options = ThreadOptions::default();

        // the rod starts one turn inside of the head, so that both become one body
        let start = top - self.pitch;
        let rod = Solid::threaded_rod(self.thread(self.length + self.pitch), &options)?;
        let screw = head.join(&rod.moved(up(start))?)?;

        let height = 0.8 * self.diameter;
        let hole = Solid::thread_cutter(self.thread(height), &options)?;
        let nut = hexagon(across, height)?.cut(&hole)?;
        // whole turns up the rod, so that the threads go into each other
        let nut = nut.moved(up(start + 3.0 * self.pitch))?;

        let screw = Part::new("screw", &screw)?;
        let nut = Part::new("nut", &nut)?;
        // the flanks are closest, and the facets of the threads take a little of their gap
        let turns = PartFit::clearance(&screw, &nut, Clearance::new(self.clearance / 2.0)?)?
            .within(Clearance::new(mm(FACETS))?)?;
        Design::new(printer, vec![screw, nut], vec![turns], vec![])
    }
}
