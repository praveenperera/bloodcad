//! Finds places of a body that no plastic of its filament covers

use std::collections::HashSet;

use feruscad_check::Point;
use feruscad_trig::hypot;

use super::gcode::{Layer, Line};

/// Size of a cell of the grid that a layer is drawn into, in mm
const CELL: f64 = 0.05;
/// A corner this close to the middle of a layer lies above or below it for the slicer, by rounding, in mm
const LEVEL: f64 = 1e-3;
/// Cells across a line of 0.42 mm, the usual one of a nozzle of 0.4 mm. A place of about that width counts as wide or not by where
/// the cells lie
const LINE: usize = 8;
/// The least area without plastic that counts, in mm2
const LEAST_AREA: f64 = 1.0;
/// The most cells of a layer, which is a body of about 500 x 500 mm. A dozen of such grids are in memory
const MOST_CELLS: usize = 100_000_000;

/// A body where it stands on its plate
#[derive(Clone, Debug)]
pub struct Placed {
    pub name: String,
    /// The number of its filament, from 1
    pub slot: u32,
    /// The filaments of its painted faces, which may reach any place
    pub paint: Vec<u32>,
    pub triangles: Vec<[Point; 3]>,
}

/// What is wrong with the bodies of an object, and what a person should only know
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Findings {
    pub problems: Vec<String>,
    pub notes: Vec<String>,
}

/// Lists the bodies of one object that their own filament leaves out somewhere, by at least 1 mm² in one piece of a layer, and
/// paint that no layer has
///
/// A place narrower than a line that is missing in one layer only is a note, since a rounding or a slope often ends in one. The
/// G-code has to be filled to 100%. Gaps thinner than about 0.2 mm do not count, since they also lie between lines of a full
/// layer, nor do gaps behind the walls, such as between the infill of two filaments
pub fn left_out(object: &[Placed], layers: &[Layer], has_raft: bool) -> Findings {
    let mut out = Findings::default();
    let used: HashSet<u32> = layers
        .iter()
        .flat_map(|layer| layer.lines.iter().map(|line| line.slot))
        .collect();
    // nothing of the object is missing in the place of its raft
    let (start, lift) = match layers.first() {
        Some(first) if has_raft => {
            let start = first.top - first.height;
            let corners = object.iter().flat_map(|own| own.triangles.iter().flatten());
            let low = corners.map(|p| p.z).fold(f64::INFINITY, f64::min);
            (start, start - low)
        }
        _ => (0.0, 0.0),
    };
    for body in object {
        body_left_out(body, layers, start, lift, &mut out);
        let mut paint = body.paint.clone();
        paint.sort_unstable();
        paint.dedup();
        for color in paint.into_iter().filter(|own| !used.contains(own)) {
            out.problems.push(format!(
                "{} has faces in filament {color}, which prints nothing",
                body.name
            ));
        }
    }
    out
}

/// A layer in which a body lacks something
struct Missing {
    top: f64,
    places: Vec<Spot>,
    /// A place in it is as wide as a line, or goes on in the next layer or in the one before
    is_lost: bool,
}

fn body_left_out(body: &Placed, layers: &[Layer], start: f64, lift: f64, out: &mut Findings) {
    let name = &body.name;
    let raised = |t: &[Point; 3]| t.map(|p| [p.x, p.y, p.z + lift]);
    let triangles: Vec<[[f64; 3]; 3]> = body.triangles.iter().map(raised).collect();
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    for corner in triangles.iter().flatten() {
        for axis in 0..3 {
            low[axis] = low[axis].min(corner[axis]);
            high[axis] = high[axis].max(corner[axis]);
        }
    }
    let count = |axis: usize| ((high[axis] - low[axis]) / CELL).ceil().max(0.0) as usize;
    let frame = Frame {
        columns: count(0),
        rows: count(1),
        x0: low[0],
        y0: low[1],
    };
    if frame.columns.saturating_mul(frame.rows) > MOST_CELLS {
        out.problems.push(format!(
            "{name} is too large to compare with what is printed, so nobody can tell whether all of it is"
        ));
        return;
    }
    let mut view = View::new(body, &triangles, frame, [low[2], high[2]]);
    let reaches: Vec<Layer> = with_skipped(layers, high[2] + LEVEL, start)
        .into_iter()
        .filter(|own| own.top > low[2] - own.height && own.top - own.height < high[2] + own.height)
        .collect();
    let mut inside = view.grid();
    let mut open = view.grid();
    let (mut all, mut bare) = (0_usize, 0_usize);
    let mut missing: Vec<Missing> = Vec::new();
    let mut found_before: Vec<Spot> = Vec::new();
    // whether the last entry of `missing` is the layer below
    let mut is_next = false;
    let mut last = view.nothing();
    let mut here = match reaches.first() {
        Some(first) => view.cells(first),
        None => view.nothing(),
    };
    for n in 0..reaches.len() {
        let next = match reaches.get(n + 1) {
            Some(layer) => view.cells(layer),
            None => view.nothing(),
        };
        compare(&last, &here, &next, &mut inside, &mut open);
        let within = marked(&inside);
        all += usize::from(within > 0);
        let found = gaps(&open, &inside, &view.frame);
        if is_next && let Some(below) = missing.last_mut() {
            below.is_lost |= goes_on(&below.places, &found, view.frame.columns);
        }
        let is_place = |own: &&Spot| own.cells.len() as f64 * CELL * CELL >= LEAST_AREA;
        let places: Vec<Spot> = found.iter().filter(is_place).cloned().collect();
        is_next = !places.is_empty();
        if is_next {
            missing.push(Missing {
                top: here.top,
                is_lost: places.iter().any(|own| own.is_wide)
                    || goes_on(&places, &found_before, view.frame.columns),
                places,
            });
            bare += usize::from(2 * marked(&open) > within);
        }
        found_before = found;
        // a large part has layers of many megabytes, so they are used again
        view.done(std::mem::replace(
            &mut last,
            std::mem::replace(&mut here, next),
        ));
    }
    if all == 0 {
        out.problems.push(format!("{name} is too low for a layer"));
        return;
    }
    // everything that a body has is lost, if every layer lacks most of it
    let (lost, slivers): (Vec<Missing>, Vec<Missing>) = missing
        .into_iter()
        .partition(|own| bare == all || own.is_lost);
    if let Some(first) = lost.first() {
        let whose = if body.paint.is_empty() {
            format!("filament {}", body.slot)
        } else {
            "its filaments".into()
        };
        out.problems.push(format!(
            "{name} is left out by {whose} in {} of {all} layers, first at z = {}",
            lost.len(),
            height(first.top)
        ));
    }
    if !slivers.is_empty() {
        let tops: Vec<String> = slivers.iter().take(3).map(|own| height(own.top)).collect();
        let more = match slivers.len() {
            0..=3 => String::new(),
            count => format!(" and {} more", count - 3),
        };
        out.notes.push(format!(
            "{name} has a sliver narrower than a line, which is not printed, in a single layer at z = {}{more}. That is harmless where a rounding or a slope ends, and a loss where a stroke or a rib should be",
            tops.join(", ")
        ));
    }
}

fn height(top: f64) -> String {
    ((top * 100.0).round() / 100.0).to_string()
}

/// Adds the layers that an object needs and the G-code skips, as nothing is printed there, up to a height
fn with_skipped(layers: &[Layer], high: f64, low: f64) -> Vec<Layer> {
    // the first layer can be higher or lower than the others
    let usual = layers.get(1).or(layers.first());
    let usual = usual.map_or(0.2, |own| own.height);
    let mut all = Vec::new();
    let mut below = low;
    let skip = |until: f64, below: &mut f64, all: &mut Vec<Layer>| {
        while until - *below > usual / 2.0 {
            *below += usual;
            all.push(Layer {
                top: *below,
                height: usual,
                lines: Vec::new(),
            });
        }
    };
    for layer in layers {
        skip(layer.top - layer.height, &mut below, &mut all);
        all.push(layer.clone());
        below = layer.top;
    }
    skip(high, &mut below, &mut all);
    all
}

/// Where the cells of a grid lie on the plate
struct Frame {
    columns: usize,
    rows: usize,
    x0: f64,
    y0: f64,
}

/// One byte for each cell, 0 or 1
type Grid = Vec<u8>;

/// A layer as cells of a grid: the body just below and just above the height at which the slicer cuts, and where its filament goes
struct Cells {
    top: f64,
    below: Grid,
    above: Grid,
    printed: Grid,
}

/// Turns the layers of a body into cells, from the lowest to the highest
struct View<'a> {
    body: &'a Placed,
    cuts: Cuts<'a>,
    frame: Frame,
    /// The heights of all corners, sorted
    levels: Vec<f64>,
    reach: [f64; 2],
    spare: Vec<Grid>,
}

impl<'a> View<'a> {
    fn new(
        body: &'a Placed,
        triangles: &'a [[[f64; 3]; 3]],
        frame: Frame,
        reach: [f64; 2],
    ) -> Self {
        let mut levels: Vec<f64> = triangles.iter().flatten().map(|own| own[2]).collect();
        levels.sort_unstable_by(f64::total_cmp);
        levels.dedup();
        Self {
            body,
            cuts: Cuts::new(triangles, frame.y0, frame.rows),
            frame,
            levels,
            reach,
            spare: Vec::new(),
        }
    }

    fn grid(&mut self) -> Grid {
        match self.spare.pop() {
            Some(mut own) => {
                own.fill(0);
                own
            }
            None => vec![0; self.frame.columns * self.frame.rows],
        }
    }

    fn nothing(&mut self) -> Cells {
        Cells {
            top: 0.0,
            below: self.grid(),
            above: self.grid(),
            printed: self.grid(),
        }
    }

    fn done(&mut self, cells: Cells) {
        self.spare.extend([cells.below, cells.above, cells.printed]);
    }

    fn section(&mut self, z: f64, is_over: bool) -> Grid {
        let mut out = self.grid();
        let [low, high] = self.reach;
        if self.frame.columns == 0 || z < low - LEVEL || z > high + LEVEL {
            return out;
        }
        let x0 = self.frame.x0;
        let rows = self.cuts.at(z, is_over);
        for (row, crossings) in out.chunks_exact_mut(self.frame.columns).zip(rows) {
            for [start, end] in crossings.as_chunks().0 {
                mark(row, (start - x0) / CELL, (end - x0) / CELL);
            }
        }
        out
    }

    fn cells(&mut self, layer: &Layer) -> Cells {
        let mut printed = self.grid();
        for line in &layer.lines {
            if line.slot == self.body.slot || self.body.paint.contains(&line.slot) {
                draw(&mut printed, &self.frame, line);
            }
        }
        let middle = layer.top - layer.height / 2.0;
        let below = self.section(middle, false);
        // without a corner there, nothing starts or ends at the cut
        let near = self.levels.partition_point(|own| *own < middle - LEVEL);
        let is_level = self
            .levels
            .get(near)
            .is_some_and(|own| *own <= middle + LEVEL);
        let above = if is_level {
            self.section(middle, true)
        } else {
            let mut own = self.grid();
            own.copy_from_slice(&below);
            own
        };
        Cells {
            top: layer.top,
            below,
            above,
            printed,
        }
    }
}

/// Finds where rows of cells enter and leave a body at a height. While the heights rise from one call to the next, only the
/// triangles around each one are looked at
struct Cuts<'a> {
    triangles: &'a [[[f64; 3]; 3]],
    /// The triangles by their lowest corners
    waiting: Vec<(f64, usize)>,
    /// How many of these were met
    met: usize,
    here: Vec<usize>,
    last: f64,
    y0: f64,
    rows: Vec<Vec<f64>>,
}

impl<'a> Cuts<'a> {
    fn new(triangles: &'a [[[f64; 3]; 3]], y0: f64, rows: usize) -> Self {
        let lowest = |t: &[[f64; 3]; 3]| t.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        let mut waiting: Vec<(f64, usize)> = triangles
            .iter()
            .enumerate()
            .map(|(at, own)| (lowest(own), at))
            .collect();
        waiting.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        Self {
            triangles,
            waiting,
            met: 0,
            here: Vec::new(),
            last: f64::NEG_INFINITY,
            y0,
            rows: vec![Vec::new(); rows],
        }
    }

    /// The places where each row enters and leaves the body
    ///
    /// Corners at the height itself count as below it when `is_over` is set, and as above it otherwise. So a level face there
    /// makes a difference, and a slope is cut at the same place either way
    fn at(&mut self, z: f64, is_over: bool) -> &[Vec<f64>] {
        let side = z + if is_over { LEVEL } else { -LEVEL };
        // layers of very different heights can have their middles in another order
        if z < self.last {
            self.here.clear();
            self.met = 0;
        }
        self.last = z;
        self.rows.iter_mut().for_each(Vec::clear);
        let triangles = self.triangles;
        self.here
            .retain(|&own| triangles[own].iter().any(|p| p[2] > z - LEVEL));
        while let Some(&(low, own)) = self.waiting.get(self.met)
            && low <= z + LEVEL
        {
            self.here.push(own);
            self.met += 1;
        }
        for &own in &self.here {
            let t = &triangles[own];
            let is_above = t.map(|p| p[2] > side);
            // the plane passes one corner on its way to each of the other two
            let alone = match is_above {
                [a, b, c] if a == b && b == c => continue,
                [a, b, _] if a == b => 2,
                [a, _, c] if a == c => 1,
                _ => 0,
            };
            let from = t[alone];
            let mut ends = [t[(alone + 1) % 3], t[(alone + 2) % 3]].map(|to| {
                let share = ((z - from[2]) / (to[2] - from[2])).clamp(0.0, 1.0);
                [0, 1].map(|axis| from[axis] + share * (to[axis] - from[axis]))
            });
            if ends[0][1] > ends[1][1] {
                ends.swap(0, 1);
            }
            let [[ax, ay], [bx, by]] = ends;
            let first = ((ay - self.y0) / CELL - 0.5).ceil().max(0.0) as usize;
            for (row, crossings) in self.rows.iter_mut().enumerate().skip(first) {
                let y = self.y0 + (row as f64 + 0.5) * CELL;
                if y >= by {
                    break;
                }
                if y >= ay {
                    crossings.push(ax + (y - ay) / (by - ay) * (bx - ax));
                }
            }
        }
        for row in &mut self.rows {
            row.sort_unstable_by(f64::total_cmp);
        }
        &self.rows
    }
}

/// Marks the cells whose middle a line covers. It has round ends
fn draw(cells: &mut [u8], frame: &Frame, line: &Line) {
    let ([ax, ay], [bx, by], r) = (line.from, line.to, line.width / 2.0);
    let long = hypot(bx - ax, by - ay);
    if long == 0.0 || frame.columns == 0 {
        return;
    }
    let (ux, uy) = ((bx - ax) / long, (by - ay) / long);
    let first = ((ay.min(by) - r - frame.y0) / CELL - 0.5).ceil().max(0.0) as usize;
    let last = ((ay.max(by) + r - frame.y0) / CELL - 0.5).ceil().max(0.0) as usize;
    for row in first..last.min(frame.rows) {
        let up = frame.y0 + (row as f64 + 0.5) * CELL - ay;
        let down = up - (by - ay);
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for (off, x) in [(up, ax), (down, bx)] {
            if off.abs() <= r {
                let half = (r * r - off * off).sqrt();
                low = low.min(x - half);
                high = high.max(x + half);
            }
        }
        // the straight piece lies between its two sides, and between its two ends
        let (mut left, mut right) = (f64::NEG_INFINITY, f64::INFINITY);
        if uy != 0.0 {
            let (middle, half) = (up * ux / uy, r / uy.abs());
            left = middle - half;
            right = middle + half;
        } else if up.abs() > r {
            continue;
        }
        if ux != 0.0 {
            let start = -up * uy / ux;
            let end = start + long / ux;
            left = left.max(start.min(end));
            right = right.min(start.max(end));
        } else if up * uy < 0.0 || up * uy > long {
            right = f64::NEG_INFINITY;
        }
        if left <= right {
            low = low.min(ax + left);
            high = high.max(ax + right);
        }
        let start = row * frame.columns;
        let row = &mut cells[start..start + frame.columns];
        mark(row, (low - frame.x0) / CELL, (high - frame.x0) / CELL);
    }
}

/// Marks the cells of a row whose middle lies between two places, both counted in cells
fn mark(row: &mut [u8], from: f64, to: f64) {
    // a number outside of the row ends at its edge, also one that is infinite
    let start = (from - 0.5).ceil().max(0.0) as usize;
    let end = ((to - 0.5).ceil().max(0.0) as usize).min(row.len());
    if start < end {
        row[start..end].fill(1);
    }
}

/// Marks the cells of a layer where the body has to be printed, and those of them where it is not, from the layers around it
fn compare(last: &Cells, here: &Cells, next: &Cells, inside: &mut [u8], open: &mut [u8]) {
    let around = here.below.iter().zip(&here.above).zip(&here.printed);
    let around = around.zip(&last.above);
    let after = next.below.iter().zip(&next.above).zip(&next.printed);
    let out = inside.iter_mut().zip(open);
    for (((((below, above), printed), before), ((later, latest), after)), (inside, open)) in
        around.zip(after).zip(out)
    {
        let starts = above & !below;
        let ends = below & !above;
        // what starts or ends at the cut may print in this layer or not, but it has to print once. What reaches the next cut
        // too counts there, and what only lies between two cuts counts here
        *inside = (above | below) & !((starts & later & latest) | (ends & before));
        *open = *inside & !printed & !(starts & later & after);
    }
}

fn marked(cells: &[u8]) -> usize {
    cells.iter().map(|own| usize::from(*own)).sum()
}

/// A piece of a layer without plastic
#[derive(Clone)]
struct Spot {
    cells: Vec<usize>,
    /// The box around them, in cells
    low: [usize; 2],
    high: [usize; 2],
    /// Whether a line of plastic fits into it
    is_wide: bool,
}

/// Whether a place narrower than a line goes on in the layer above or below, as a wall or a rib does
///
/// There, a smaller place counts too, since a rib may get shorter from one layer to the next. Places that share no cell need room
/// for a slope between them
fn goes_on(places: &[Spot], others: &[Spot], columns: usize) -> bool {
    places
        .iter()
        .any(|a| others.iter().any(|b| is_beside(a, b, columns)))
}

fn is_beside(a: &Spot, b: &Spot, columns: usize) -> bool {
    if (0..2).any(|axis| a.low[axis] > b.high[axis] + LINE || b.low[axis] > a.high[axis] + LINE) {
        return false;
    }
    // the boxes around two slanted places can meet although the places are far apart. Room around the grid keeps a row from
    // reaching into the next one
    let across = columns + 2 * LINE;
    let at = |cell: usize| (cell / columns + LINE) * across + cell % columns + LINE;
    let near: HashSet<usize> = a
        .cells
        .iter()
        .flat_map(|&cell| at(cell) - LINE..=at(cell) + LINE)
        .collect();
    b.cells.iter().any(|&cell| {
        (0..=2 * LINE).any(|row| near.contains(&(at(cell) - LINE * across + row * across)))
    })
}

/// The cells of a disc that fits into a line at any angle, from the corner between four cells
fn disc() -> impl Iterator<Item = [isize; 2]> {
    let half = LINE as isize / 2;
    let all = (-half..half).flat_map(move |j| (-half..half).map(move |i| [i, j]));
    all.filter(|[i, j]| hypot(*i as f64 + 0.5, *j as f64 + 0.5) <= 3.85)
}

/// Pieces without plastic that reach the edge of the body. What is less than three cells wide does not count
fn gaps(open: &[u8], inside: &[u8], frame: &Frame) -> Vec<Spot> {
    let Frame { columns, rows, .. } = *frame;
    if columns < 3 || rows < 3 {
        return Vec::new();
    }
    let mut starts = Vec::new();
    for j in 1..rows - 1 {
        let row = &open[j * columns..(j + 1) * columns];
        // nearly all cells are 0, which this skips quickly
        if row.iter().all(|own| *own == 0) {
            continue;
        }
        for (i, own) in row.iter().enumerate().take(columns - 1).skip(1) {
            let at = j * columns + i;
            let is_full = |start: usize| open[start - 1..=start + 1] == [1, 1, 1];
            if *own == 1 && is_full(at) && is_full(at - columns) && is_full(at + columns) {
                starts.push(at);
            }
        }
    }
    if starts.is_empty() {
        return Vec::new();
    }
    let mut wide = vec![false; open.len()];
    let mut counted = vec![false; open.len()];
    for &at in &starts {
        wide[at] = true;
    }
    let is_at_edge = |at: usize| {
        let i = at % columns;
        i == 0
            || i + 1 == columns
            || at < columns
            || at + columns >= inside.len()
            || [at - 1, at + 1, at - columns, at + columns]
                .iter()
                .any(|&own| inside[own] == 0)
    };
    let fits = |cell: usize| {
        let (i, j) = (cell % columns, cell / columns);
        disc().all(|[di, dj]| {
            let place = i.checked_add_signed(di).zip(j.checked_add_signed(dj));
            place.is_some_and(|(i, j)| i < columns && j < rows && open[j * columns + i] == 1)
        })
    };
    let mut out = Vec::new();
    let mut waiting = Vec::new();
    for start in starts {
        if !std::mem::take(&mut wide[start]) {
            continue;
        }
        let mut cells = Vec::new();
        waiting.push(start);
        while let Some(at) = waiting.pop() {
            // a start is never at the edge of the grid, so all cells around it are there
            for row in [at - columns, at, at + columns] {
                let three = counted.iter_mut().enumerate().take(row + 2).skip(row - 1);
                for (cell, is_counted) in three {
                    if !std::mem::replace(is_counted, true) {
                        cells.push(cell);
                    }
                }
            }
            for next in [at - 1, at + 1, at - columns, at + columns] {
                if std::mem::take(&mut wide[next]) {
                    waiting.push(next);
                }
            }
        }
        if !cells.iter().any(|&own| is_at_edge(own)) {
            continue;
        }
        let (mut low, mut high) = ([columns, rows], [0, 0]);
        for &cell in &cells {
            for (axis, own) in [cell % columns, cell / columns].into_iter().enumerate() {
                low[axis] = low[axis].min(own);
                high[axis] = high[axis].max(own);
            }
        }
        out.push(Spot {
            is_wide: cells.iter().any(|&own| fits(own)),
            cells,
            low,
            high,
        });
    }
    out
}

#[cfg(test)]
mod tests;
