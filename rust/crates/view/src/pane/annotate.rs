//! Names, rulers, axes, the scale and marked places over a view

use bloodcad_kernel::trig::hypot;
use bloodcad_kernel::{Bounds, Color, V3};

use crate::camera::Axis;
use crate::font::text_width;
use crate::paint::{AXES, BED, BORDER, GRID, INK, PAPER, PROBLEM, QUIET, SPOT};
use crate::pane::{Frame, Ruler};
use crate::picture::Picture;
use crate::scene::{Bed, Scene};
use crate::words::{decimals_of, fixed, round_length, short, trimmed};

/// The field between the rulers, in pixels
struct Field {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

/// The names of marked places that a view has already, so that no other one covers them
struct Names {
    /// Left, right and upper border of each in pixels
    taken: Vec<[f64; 3]>,
    /// The highest and the lowest place for the top of a name
    range: [f64; 2],
    /// Pixels between the tops of two names above each other
    line: f64,
    /// Pixels between two names side by side, so that two numbers do not read as one
    gap: f64,
}

/// Coordinates up to a kilometer have no exact numbers closer together than this, in mm
const LEAST_STEP: f64 = 1e-9;

/// So many lines may a name stand above or below its best place. Farther off it would seem to belong
/// to another mark
const MOST_LINES: u32 = 2;

impl Names {
    /// Finds the place of a name next to where it would be best: first above it, then below. With
    /// no room near its mark it covers others
    fn place(&mut self, left: f64, right: f64, best: f64) -> f64 {
        let [highest, lowest] = self.range;
        let step = |i: u32| f64::from(i) * self.line;
        let above = (0..=MOST_LINES)
            .map(|i| best - step(i))
            .take_while(|&y| y >= highest);
        let below = (1..=MOST_LINES)
            .map(|i| best + step(i))
            .take_while(|&y| y <= lowest);
        let is_free = |top: f64| {
            let beside = |&[from, to, at]: &[f64; 3]| {
                right + self.gap <= from || left >= to + self.gap || (top - at).abs() >= self.line
            };
            self.taken.iter().all(beside)
        };
        let top = above.chain(below).find(|&y| is_free(y)).unwrap_or(best);
        self.taken.push([left, right, top]);
        top
    }
}

/// A number on a ruler
pub(crate) struct Mark {
    /// Where it is along the ruler, in pixels
    pub spot: f64,
    pub text: String,
    /// Whether the parts end here. All others are round numbers
    pub end: bool,
    /// Whether there is room for its text
    pub shown: bool,
}

impl Mark {
    fn color(&self) -> Color {
        if self.end { INK } else { QUIET }
    }
}

impl Ruler {
    /// Dots between the middles of two numbers, so that they do not touch
    fn apart(&self, one: &str, two: &str) -> f64 {
        if self.level {
            (3.0 * (one.len() + two.len()) as f64 + 4.0).max(26.0)
        } else {
            9.0
        }
    }
}

impl Frame {
    fn field(&self) -> Field {
        let k = self.size as f64;
        Field {
            left: self.ruler,
            right: self.width as f64 - 6.0 * k,
            top: 18.0 * k,
            bottom: self.height as f64 - 29.0 * k,
        }
    }

    /// The length between two round numbers of a ruler
    fn step(&self, ruler: Ruler) -> f64 {
        // numbers side by side need more room than numbers above each other
        let k = self.size as f64;
        if !ruler.level {
            return round_length(15.0 * k / self.scale);
        }
        let step = round_length(30.0 * k / self.scale);
        let half = self.width as f64 / 2.0 / self.scale;
        let farthest = fixed(self.middle.x.abs() + half, decimals_of(step));
        let longest = farthest.len() as f64 + 1.0;
        round_length((6.0 * longest + 4.0).max(30.0) * k / self.scale)
    }

    /// The round numbers of a ruler from one pixel to another: where each shows, and its coordinate
    fn ticks(&self, ruler: Ruler, from: f64, to: f64) -> Vec<(f64, f64)> {
        let step = self.step(ruler);
        if step < LEAST_STEP {
            return Vec::new();
        }
        let unit = ruler.axis.unit();
        // coordinate of the middle on this axis, and which way it grows on the picture
        let (right, up) = (self.camera.right, self.camera.up);
        let center = (right * self.middle.x + up * self.middle.y).dot(unit);
        let grows = ruler.along.dot(unit);
        let reach = (self.width + self.height) as f64 / self.scale;
        let mut list = Vec::new();
        let mut i = ((center - reach) / step).ceil();
        while i * step <= center + reach {
            let off = (i * step - center) * grows * self.scale;
            let spot = if ruler.level {
                self.center[0] + off
            } else {
                self.center[1] - off
            };
            if (from..=to).contains(&spot) {
                list.push((spot, i * step + 0.0));
            }
            i += 1.0;
        }
        list
    }

    /// All marks of one ruler. The ends of the parts come first, and push out round numbers beside
    /// them
    fn numbers(&self, b: Bounds, ruler: Ruler, from: f64, to: f64) -> Vec<Mark> {
        let k = self.size as f64;
        let ends = [b.low, b.high].map(|p| {
            let spot = self.inside(p)[usize::from(!ruler.level)];
            (spot, short(p.dot(ruler.axis.unit())))
        });
        let is_apart = |spot: f64, text: &str, end: &(f64, String)| {
            (end.0 - spot).abs() >= k * ruler.apart(text, &end.1)
        };
        // a part that is too thin for two numbers has only the round ones
        let fits = ends[0].1 != ends[1].1 && is_apart(ends[0].0, &ends[0].1, &ends[1]);
        let mut list = Vec::new();
        let decimals = decimals_of(self.step(ruler));
        for (spot, at) in self.ticks(ruler, from, to) {
            let text = trimmed(at, decimals);
            let shown = !fits || ends.iter().all(|end| is_apart(spot, &text, end));
            list.push(Mark {
                spot,
                text,
                end: false,
                shown,
            });
        }
        if fits {
            let ends = ends.into_iter().map(|(spot, text)| Mark {
                spot,
                text,
                end: true,
                shown: true,
            });
            list.splice(0..0, ends.filter(|m| (from..=to).contains(&m.spot)));
        }
        list
    }

    /// Draws what lies behind the parts: ruler lines and the outline of the bed
    pub(super) fn draw_paper(&self, picture: &mut Picture, bed: Option<Bed>) {
        if let Some([level, upright]) = self.rulers() {
            let f = self.field();
            let (left, top) = (f.left as i64, f.top as i64);
            for (spot, _) in self.ticks(level, f.left, f.right) {
                picture.fill(spot.floor() as i64, top, 1, (f.bottom - f.top) as i64, GRID);
            }
            for (spot, _) in self.ticks(upright, f.top, f.bottom) {
                picture.fill(
                    left,
                    spot.floor() as i64,
                    (f.right - f.left) as i64,
                    1,
                    GRID,
                );
            }
        }
        if let Some(bed) = bed {
            let corners = bed.corners().map(|p| self.inside(p));
            for (i, &from) in corners.iter().enumerate() {
                picture.line(from, corners[(i + 1) % 4], 2.0, BED);
            }
        }
    }

    /// Draws names, rulers, axes, the scale and marked places over the finished pixels
    pub fn annotate(&self, p: &mut Picture, s: &Scene) {
        let size = self.size;
        let k = size as i64;
        let (width, height) = (self.width as i64, self.height as i64);
        let numbers = self.all_numbers(s.part_bounds);
        p.frame(0, 0, width, height, BORDER);
        if s.zoom.is_some() {
            // a zoom fills the whole view, so the names and rulers get their ground back
            let f = self.field();
            let (top, bottom) = (f.top as i64, f.bottom as i64);
            p.fill(0, 0, width, top, PAPER);
            p.fill(0, bottom, width, height - bottom, PAPER);
            if numbers.is_some() {
                p.fill(0, 0, self.ruler as i64, height, PAPER);
            }
            p.frame(0, 0, width, height, BORDER);
        }

        let (name, _) = self.view.title();
        p.text(5 * k, 5 * k, size, INK, name);
        // a second print one pixel to the right makes the name bold
        p.text(5 * k + 1, 5 * k, size, INK, name);
        let after = 11 * k + text_width(name, size) as i64;
        p.text(
            after,
            5 * k,
            size,
            QUIET,
            &self.caption(width - after - 2 * k),
        );

        if let Some(numbers) = numbers {
            self.draw_rulers(p, numbers);
            self.draw_axes(p, [14 * k, height - 9 * k], 8.0);
        } else {
            self.draw_axes(p, [26 * k, height - 14 * k], 15.0);
        }
        self.draw_scale(p, width - 8 * k, height - 5 * k);

        let f = self.field();
        let line = 10.0 * size as f64;
        let mut names = Names {
            taken: Vec::new(),
            range: [f.top, f.bottom - line],
            line,
            gap: 4.0 * size as f64,
        };
        if self.view.cut().is_none() {
            for (i, o) in s.overlaps.iter().enumerate() {
                // the ring goes around the place, so that it does not hide it
                let k = size as f64;
                let radius = (o.size.len() * self.scale / 2.0).max(4.0 * k) + 3.0 * k;
                self.call_out(
                    p,
                    o.middle,
                    radius,
                    &format!("collision {}", i + 1),
                    PROBLEM,
                    &mut names,
                );
            }
        }
        for spot in s.spots {
            self.draw_spot(p, spot.at, &spot.name, &mut names);
        }
    }

    /// What stands beside the name of the view, or less of it where a narrow view has only so many
    /// pixels. It is never cut off, as half a number would be a wrong one
    fn caption(&self, room: i64) -> String {
        let (_, from) = self.view.title();
        let brief = if self.enlarged {
            Some("larger scale")
        } else if self.view.cut().is_some() {
            from.split_once(" through ").map(|(slant, _)| slant)
        } else {
            from.split_once(", ").map(|(height, _)| height)
        };
        let brief = brief.unwrap_or_default().to_owned();
        let whole = if self.enlarged {
            format!("{from}, larger scale")
        } else {
            from
        };
        let fits = |text: &String| text_width(text, self.size) as i64 <= room;
        [whole, brief].into_iter().find(fits).unwrap_or_default()
    }

    /// The marks of both rulers, for parts in this box
    pub fn all_numbers(&self, b: Bounds) -> Option<[Vec<Mark>; 2]> {
        let [level, upright] = self.rulers()?;
        let (f, k) = (self.field(), self.size as f64);
        // the numbers of the upright ruler stay clear of the title and of the other ruler
        let (top, bottom) = (f.top + 3.0 * k, f.bottom - 1.5 * k);
        Some([
            self.numbers(b, level, f.left, f.right),
            self.numbers(b, upright, top, bottom),
        ])
    }

    fn draw_rulers(&self, p: &mut Picture, [level, upright]: [Vec<Mark>; 2]) {
        let size = self.size;
        let k = size as i64;
        let f = self.field();
        let (left, top, base) = (f.left as i64, f.top as i64, f.bottom as i64);
        let thick = |m: &Mark| if m.end { k } else { 1 };
        for m in level {
            let x = m.spot.floor() as i64;
            p.fill(x, base, thick(&m), 3 * k, m.color());
            if m.shown {
                // the last number may be wider than the room beside the part
                let wide = text_width(&m.text, size) as i64;
                let from = (x - wide / 2).min(self.width as i64 - wide - 2 * k);
                p.text(from, base + 4 * k, size, m.color(), &m.text);
            }
        }
        for m in upright {
            let y = m.spot.floor() as i64;
            p.fill(left - 3 * k, y, 3 * k, thick(&m), m.color());
            // a number that lost its first digit at the border would be a wrong one
            let from = left - 4 * k - text_width(&m.text, size) as i64;
            if m.shown && from > 0 {
                p.text(from, y - 3 * k, size, m.color(), &m.text);
            }
        }
        p.fill(left, base, (f.right - f.left) as i64, 1, QUIET);
        p.fill(left, top, 1, (f.bottom - f.top) as i64, QUIET);
    }

    /// Text with a white rim, to be read on any ground
    fn clear_text(&self, p: &mut Picture, left: i64, top: i64, color: Color, text: &str) {
        for dx in [-2, 0, 2] {
            for dy in [-2, 0, 2] {
                p.text(left + dx, top + dy, self.size, PAPER, text);
            }
        }
        p.text(left, top, self.size, color, text);
    }

    /// Whether the view shows its parts at this pixel, and not a title, a ruler or the scale
    fn is_in_field(&self, [x, y]: [f64; 2]) -> bool {
        let f = self.field();
        let left = if self.rulers().is_some() { f.left } else { 0.0 };
        (left..self.width as f64).contains(&x) && (f.top..f.bottom).contains(&y)
    }

    /// A ring around a place with its name, or nothing if the place is outside
    fn call_out(
        &self,
        p: &mut Picture,
        place: V3,
        radius: f64,
        name: &str,
        color: Color,
        names: &mut Names,
    ) {
        let [x, y] = self.inside(place);
        let k = self.size as f64;
        let right = self.width as f64;
        if !self.is_in_field([x, y]) {
            return;
        }
        p.ring([x, y], radius, 2.5 * k, PAPER);
        p.ring([x, y], radius, 1.2 * k, color);
        let wide = text_width(name, self.size) as f64;
        let reach = 0.8 * radius + 3.0 * k;
        let from = if x + reach + wide < right - 2.0 * k {
            x + reach
        } else {
            (x - reach - wide).max(2.0 * k)
        };
        let best = (y - 0.8 * radius - 7.0 * k).max(18.0 * k);
        let height = names.place(from, from + wide, best);
        self.clear_text(p, from as i64, height as i64, color, name);
    }

    /// A ring with a cross at a place, or nothing if the place is outside
    fn draw_spot(&self, p: &mut Picture, place: V3, name: &str, names: &mut Names) {
        let [x, y] = self.inside(place);
        if !self.is_in_field([x, y]) {
            return;
        }
        let k = self.size as f64;
        for (thick, color) in [(1.7 * k, PAPER), (0.7 * k, SPOT)] {
            p.line([x - 10.0 * k, y], [x + 10.0 * k, y], thick, color);
            p.line([x, y - 10.0 * k], [x, y + 10.0 * k], thick, color);
        }
        self.call_out(p, place, 7.0 * k, name, SPOT, names);
    }

    /// The three axes as they point in this view, `long` dots each. One that points at the viewer
    /// or away from it is left out
    fn draw_axes(&self, p: &mut Picture, corner: [i64; 2], long: f64) {
        let k = self.size as f64;
        let long = long * k;
        let [x, y] = corner.map(|c| c as f64);
        for (axis, color) in Axis::ALL.into_iter().zip(AXES) {
            let d = self.camera.see(axis.unit());
            if d.x.abs() < 1e-9 && d.y.abs() < 1e-9 {
                continue;
            }
            p.line([x, y], [x + d.x * long, y - d.y * long], 1.1 * k, color);
            let far = 1.0 + 6.0 * k / (long * hypot(d.x, d.y));
            let left = x + d.x * long * far - 2.5 * k;
            let top = y - d.y * long * far - 4.0 * k;
            self.clear_text(p, left as i64, top as i64, color, axis.name());
        }
    }

    /// The width of the scale bar in pixels, and the length that it stands for
    fn scale_bar(&self) -> (i64, String) {
        // at most a third of the view, with a round length
        let most = self.width as f64 / 3.0 / self.scale;
        let long = round_length(most / 2.5);
        let text = format!("{} mm", trimmed(long, decimals_of(long)));
        ((long * self.scale).round() as i64, text)
    }

    fn draw_scale(&self, p: &mut Picture, right: i64, bottom: i64) {
        let k = self.size as i64;
        let (wide, text) = self.scale_bar();
        p.fill(right - wide, bottom - k, wide, k, INK);
        p.fill(right - wide, bottom - 4 * k, k, 4 * k, INK);
        p.fill(right - k, bottom - 4 * k, k, 4 * k, INK);
        let long = text_width(&text, self.size) as i64;
        let left = (right - wide / 2 - long / 2).min(self.width as i64 - long - 2 * k);
        // a number wider than its bar stays above the ends of the bar
        let is_inside = long <= wide - 4 * k;
        let above = if is_inside { 10 } else { 12 };
        p.text(left, bottom - above * k, self.size, INK, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Zoom;
    use crate::sheet::layout::Table;
    use crate::test_support::{at, block, is_near};
    use crate::{Cut, View};

    #[test]
    fn a_caption_is_whole_or_shorter_but_never_cut_off() {
        let parts = [block(at(0.0, 0.0, 0.0), at(20.0, 5.0, 10.0)).part("part")];
        let scene = Scene::new(&parts, None, &[], None).unwrap();
        let table = Table {
            columns: 1,
            gap: 0,
            wide: 900,
            high: 700,
            size: 2,
        };
        let slant = Cut::plane(at(10.0, 2.0, 5.0), at(1.0, 1.0, 1.0)).unwrap();
        let views = [View::Corner, View::Cut(Cut::y(2.5)), View::Cut(slant)];
        let mut frames = table.lay_out(&views, &scene);
        // a letter takes 12 pixels, and the last one 10
        let captions = |f: &Frame| [900, 274, 273, 118, 117].map(|room| f.caption(room));
        let (long, short) = ("from above, front right", "from above");
        assert_eq!(captions(&frames[0]), [long, long, short, short, ""]);
        assert_eq!(frames[2].caption(900), "at a slant through 10, 2, 5");
        assert_eq!(frames[2].caption(200), "at a slant");
        assert_eq!(frames[1].caption(118), "at y = 2.5");
        assert_eq!(frames[1].caption(117), "");
        frames[1].enlarged = true;
        assert_eq!(frames[1].caption(286), "at y = 2.5, larger scale");
        assert_eq!(frames[1].caption(285), "larger scale");
    }

    #[test]
    fn the_scale_names_its_length_however_small_it_is() {
        let parts = [block(at(0.0, 0.0, 0.0), at(0.05, 0.05, 0.05)).part("part")];
        let place = at(0.025, 0.025, 0.025);
        for (size, text) in [(0.04, "0.01 mm"), (0.00009, "0.00005 mm")] {
            let scene = Scene::new(&parts, None, &[], Some(Zoom { place, size })).unwrap();
            let table = Table {
                columns: 1,
                gap: 0,
                wide: 286,
                high: 400,
                size: 2,
            };
            let frame = &table.lay_out(&[View::Front], &scene)[0];
            let (wide, name) = frame.scale_bar();
            assert_eq!(name, text);
            let long: f64 = text.trim_end_matches(" mm").parse().unwrap();
            assert!(is_near(wide as f64, long * frame.scale, 0.5));
        }
    }

    #[test]
    fn names_at_the_same_place_do_not_cover_each_other() {
        let mut names = Names {
            taken: Vec::new(),
            range: [36.0, 200.0],
            line: 20.0,
            gap: 8.0,
        };
        // up while there is room, then two lines down, and else in the best place
        let tops = [0; 5].map(|_| names.place(10.0, 40.0, 60.0));
        assert_eq!(tops, [60.0, 40.0, 80.0, 100.0, 60.0]);
        // two numbers side by side have a gap between them
        assert_eq!(names.place(48.0, 70.0, 60.0), 60.0);
        assert_eq!(names.place(77.0, 90.0, 60.0), 40.0);
        // no more than two lines up
        let tops = [0; 4].map(|_| names.place(210.0, 240.0, 190.0));
        assert_eq!(tops, [190.0, 170.0, 150.0, 190.0]);
    }

    #[test]
    fn rulers_name_the_ends_of_the_part() {
        let parts = [block(at(-3.7, 0.0, 0.0), at(21.3, 5.0, 11.6)).part("part")];
        let scene = Scene::new(&parts, None, &[], None).unwrap();
        let table = Table {
            columns: 1,
            gap: 0,
            wide: 900,
            high: 700,
            size: 2,
        };
        let frame = &table.lay_out(&[View::Front], &scene)[0];
        let f = frame.field();
        let [level, upright] = frame.rulers().unwrap();
        let across = frame.numbers(scene.part_bounds, level, f.left, f.right);
        let up = frame.numbers(scene.part_bounds, upright, f.top, f.bottom);
        assert_eq!([&across[0].text, &across[1].text], ["-3.7", "21.3"]);
        let long = across[1].spot - across[0].spot;
        assert!(is_near(long, 25.0 * frame.scale, 1e-6));
        assert_eq!([&up[0].text, &up[1].text], ["0", "11.6"]);
        assert!(up[0].end && up[1].spot < up[0].spot);
        assert!(!across[2].end && !up[2].end);
    }
}
