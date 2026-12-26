//! What a sheet says above its views

use std::mem;

use feruscad_kernel::Color;

use crate::camera::View;
use crate::font::text_width;
use crate::paint::{self, INK, PAPER, PROBLEM};
use crate::part::{Look, Overhang, Paint, Part};
use crate::picture::Picture;
use crate::scene::{Marked, Scene};
use crate::words::{lengths, place, short};

/// How many things of one kind the heading names before it only counts them
const MOST_NAMED: usize = 8;
/// Marks that the heading explains, and the rest is counted
const MOST_NOTES: usize = 60;

/// The color that an entry explains
#[derive(Clone, Copy)]
enum Sample {
    Flat(Color),
    Hatched(Color),
}

/// One entry of the heading
struct Entry {
    sample: Option<Sample>,
    text: String,
}

impl Entry {
    fn plain(text: String) -> Self {
        Self { sample: None, text }
    }

    fn of(color: Color, text: String) -> Self {
        let sample = Some(Sample::Flat(color));
        Self { sample, text }
    }
}

/// What a scene says about itself in views like these
fn entries(s: &Scene, views: &[View]) -> Vec<Entry> {
    let b = s.part_bounds;
    let mut list = vec![
        Entry::plain(format!("size {} (x, y, z)", lengths(b.size()))),
        Entry::plain(format!("from {} to {}", place(b.low), place(b.high))),
    ];
    if !s.is_flawed() {
        let volume: f64 = s.parts.iter().map(|p| p.mesh.volume()).sum();
        list.push(Entry::plain(format!("volume {} mm3", short(volume))));
    }
    let triangles: usize = s.parts.iter().map(|p| p.mesh.triangle_count()).sum();
    list.push(Entry::plain(format!("{triangles} triangles")));
    if s.parts.len() > 1 {
        list.extend(s.parts.iter().enumerate().map(|(i, p)| {
            let glass = match p.look {
                Look::Solid => "",
                Look::SeeThrough => ", see-through",
            };
            let text = format!("{}: {}{glass}", p.name, lengths(p.bounds.size()));
            Entry::of(s.color(i), text)
        }));
    }
    if views.iter().any(|v| v.cut().is_some()) {
        list.push(Entry {
            sample: Some(Sample::Hatched(paint::CUT)),
            text: "cut face".to_owned(),
        });
    }
    if let Some(z) = s.zoom {
        let (size, at) = (short(z.size), place(z.place));
        list.push(Entry::plain(format!("zoomed to {size} mm around {at}")));
    }
    for p in s.parts {
        list.extend(cavities(p));
    }

    // parts with the same limit share an entry
    let mut hanging: Vec<Overhang> = Vec::new();
    for own in s.parts.iter().filter_map(|p| p.overhang) {
        match hanging.iter_mut().find(|h| h.limit == own.limit) {
            Some(same) => same.area += own.area,
            None => hanging.push(own),
        }
    }
    for Overhang { limit, area } in hanging {
        let text = format!(
            "overhang past {} degrees: {} mm2",
            short(limit),
            short(area)
        );
        list.push(Entry::of(paint::HANGING, text));
    }
    let chosen: f64 = s.parts.iter().map(|p| p.painted(Paint::Chosen)).sum();
    if chosen > 0.0 {
        let text = format!("chosen face: {} mm2", short(chosen));
        list.push(Entry::of(paint::CHOSEN, text));
    }

    // a place that somebody asked for comes before what the search found
    let marked = |by: Marked| s.spots.iter().filter(move |q| q.marked == by);
    let spots = marked(Marked::Asked).chain(marked(Marked::Found));
    list.extend(spots.take(MOST_NOTES).map(|q| {
        let text = format!("{}: {}", q.name, q.words);
        Entry::of(paint::SPOT, text)
    }));
    if let Some(more) = s.spots.len().checked_sub(MOST_NOTES).filter(|n| *n > 0) {
        list.push(Entry::plain(format!("and {more} more marks")));
    }
    list
}

fn cavities(p: &Part) -> Vec<Entry> {
    let all = p.cavities();
    let mut list = Vec::new();
    for c in all.iter().take(MOST_NAMED) {
        let (volume, middle) = (short(c.volume), place(c.bounds.center()));
        list.push(Entry::plain(format!(
            "sealed cavity: {volume} mm3 around {middle}, seen only in a cut"
        )));
    }
    if all.len() > MOST_NAMED {
        let (more, name) = (all.len() - MOST_NAMED, &p.name);
        list.push(Entry::plain(format!(
            "{more} smaller sealed cavities in {name}"
        )));
    }
    list
}

/// The text in lines of at most so many letters, broken at spaces, and within a word that is longer
/// than a line
fn wrapped(text: &str, most: usize) -> Vec<String> {
    let letters = |text: &str| text.chars().count();
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        if !line.is_empty() && letters(&line) + 1 + letters(word) > most {
            lines.push(mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        let mut rest = word;
        while let Some((at, _)) = rest.char_indices().nth(most) {
            // a word this long starts a line of its own
            let (first, next) = rest.split_at(at);
            lines.push(first.to_owned());
            rest = next;
        }
        line.push_str(rest);
    }
    lines.push(line);
    lines
}

/// An entry with its place: pixels from the left, and lines from the top
struct Placed {
    entry: Entry,
    left: usize,
    line: usize,
}

/// The heading of a sheet, laid out for its width
pub(crate) struct Heading {
    entries: Vec<Placed>,
    /// Lines that the entries take
    lines: usize,
    /// What is wrong, as the lines of red bars below the entries
    pub bars: Vec<String>,
    width: usize,
    size: usize,
}

impl Heading {
    pub fn new(s: &Scene, views: &[View], problems: &[String], width: usize, size: usize) -> Self {
        let most = (width - 28 * size) / (6 * size);
        let first = 8 * size;
        let (mut left, mut line) = (first, 0);
        let mut placed = Vec::new();
        for Entry { mut sample, text } in entries(s, views) {
            // an entry that is wider than the picture goes on without its color
            for text in wrapped(&text, most) {
                let sample = sample.take();
                let color = if sample.is_some() { 12 * size } else { 0 };
                let wide = text_width(&text, size) + color;
                if left > first && left + wide + first > width {
                    left = first;
                    line += 1;
                }
                placed.push(Placed {
                    entry: Entry { sample, text },
                    left,
                    line,
                });
                left += wide + 14 * size;
            }
        }
        let named = problems.iter().take(MOST_NAMED);
        let mut bars: Vec<String> = named
            .flat_map(|p| wrapped(&format!("PROBLEM: {p}"), most))
            .collect();
        if problems.len() > MOST_NAMED {
            bars.push(format!("and {} more problems", problems.len() - MOST_NAMED));
        }
        Self {
            entries: placed,
            lines: line + 1,
            bars,
            width,
            size,
        }
    }

    /// Its height in pixels
    pub fn height(&self) -> usize {
        (23 + 12 * (self.lines + self.bars.len())) * self.size
    }

    #[cfg(test)]
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|p| p.entry.text.as_str())
    }

    pub fn draw(&self, p: &mut Picture, title: &str) {
        let size = self.size;
        let k = size as i64;
        // a second print one pixel to the right makes the title bold
        p.text(8 * k, 6 * k, size + 1, INK, title);
        p.text(8 * k + 1, 6 * k, size + 1, INK, title);
        let top_of = |line: usize| (20 + 12 * line as i64) * k;
        for Placed { entry, left, line } in &self.entries {
            let (x, y) = (*left as i64, top_of(*line));
            let mut from = x;
            if let Some(sample) = entry.sample {
                let (Sample::Flat(color) | Sample::Hatched(color)) = sample;
                p.fill(x, y, 9 * k, 8 * k, color);
                if let Sample::Hatched(_) = sample {
                    for d in 0..9 * k {
                        p.fill(x + d, y + (d * 2) % (8 * k), 1, k, INK);
                    }
                }
                p.frame(x, y, 9 * k, 8 * k, INK);
                from += 12 * k;
            }
            p.text(from, y, size, INK, &entry.text);
        }
        for (i, bar) in self.bars.iter().enumerate() {
            let y = top_of(self.lines + i);
            p.fill(0, y - 2 * k, self.width as i64, 12 * k, PROBLEM);
            p.text(8 * k, y, size, PAPER, bar);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_breaks_at_spaces_and_in_words_longer_than_a_line() {
        assert_eq!(wrapped("a bc def", 4), ["a bc", "def"]);
        assert_eq!(wrapped("a bc def", 8), ["a bc def"]);
        assert_eq!(wrapped("abcdefgh i", 4), ["abcd", "efgh", "i"]);
        assert_eq!(wrapped("a \u{e9}bcdef g", 4), ["a", "\u{e9}bcd", "ef g"]);
        assert_eq!(wrapped("abcd", 4), ["abcd"]);
        assert_eq!(wrapped("", 4), [""]);
    }
}
