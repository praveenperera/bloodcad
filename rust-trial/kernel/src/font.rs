//! `cad/font.blood`, `cad/font_outline.blood` and `cad/font_kerning.blood`, for fonts with TrueType outlines
//!
//! Not ported: outlines of the kind CFF, and glyphs made of other glyphs

use crate::fault::{Fault, FontError};
use crate::math::{V2, v2};

#[derive(Clone, Copy)]
struct Table<'a> {
    bytes: &'a [u8],
}

#[derive(Clone, Copy)]
struct Span {
    at: usize,
    length: usize,
}

#[derive(Clone, Copy)]
enum Characters {
    Segments(Span),
    Groups(Span),
}

enum Kerning {
    None,
    Pairs(Span),
    Lookups { table: Span, chosen: Vec<usize> },
}

/// A font file whose tables have been looked up
pub struct Font {
    data: Vec<u8>,
    pub(crate) units: usize,
    glyph_count: usize,
    advances: Span,
    advance_count: usize,
    characters: Characters,
    places: Span,
    long_places: bool,
    glyphs: Span,
    kerning: Kerning,
}

type Read<T> = Result<T, FontError>;

fn signed(n: usize, size: usize) -> i64 {
    if 2 * n >= size { n as i64 - size as i64 } else { n as i64 }
}

impl<'a> Table<'a> {
    fn u8(self, at: usize) -> Read<usize> {
        self.bytes.get(at).map(|&b| usize::from(b)).ok_or(FontError::Truncated)
    }
    fn u16(self, at: usize) -> Read<usize> {
        Ok(self.u8(at)? * 256 + self.u8(at + 1)?)
    }
    fn u32(self, at: usize) -> Read<usize> {
        Ok(self.u16(at)? * 65536 + self.u16(at + 2)?)
    }
    fn i16(self, at: usize) -> Read<i64> {
        Ok(signed(self.u16(at)?, 65536))
    }
    fn tail(self, at: usize) -> Read<Table<'a>> {
        Ok(Table { bytes: self.bytes.get(at..).ok_or(FontError::Truncated)? })
    }
    fn part(self, at: usize, length: usize) -> Read<Table<'a>> {
        if at > self.bytes.len() || length > self.bytes.len() - at {
            return Err(FontError::Truncated);
        }
        Ok(Table { bytes: &self.bytes[at..at + length] })
    }
    fn follow(self, at: usize) -> Read<Table<'a>> {
        self.tail(self.u16(at)?)
    }
}

fn tag(name: &[u8; 4]) -> usize {
    u32::from_be_bytes(*name) as usize
}

struct Directory<'a> {
    file: Table<'a>,
    tables: Vec<(usize, Span)>,
}

impl<'a> Directory<'a> {
    fn read(data: &'a [u8]) -> Read<Directory<'a>> {
        let file = Table { bytes: data };
        if data.len() < 12 {
            return Err(FontError::NotAFont);
        }
        let kind = file.u32(0)?;
        if [b"wOFF", b"wOF2", b"ttcf"].iter().any(|t| tag(t) == kind) {
            return Err(FontError::Packed);
        }
        if kind != 0x0001_0000 && kind != tag(b"true") && kind != tag(b"OTTO") {
            return Err(FontError::NotAFont);
        }
        let mut tables = vec![];
        for i in 0..file.u16(4)? {
            let entry = 12 + 16 * i;
            let span = Span { at: file.u32(entry + 8)?, length: file.u32(entry + 12)? };
            file.part(span.at, span.length)?;
            tables.push((file.u32(entry)?, span));
        }
        Ok(Directory { file, tables })
    }
    fn find(&self, name: &[u8; 4]) -> Option<Span> {
        let wanted = tag(name);
        self.tables.iter().find(|t| t.0 == wanted).map(|t| t.1)
    }
    fn need(&self, name: &[u8; 4]) -> Read<Span> {
        self.find(name).ok_or(FontError::MissingTable)
    }
    fn table(&self, span: Span) -> Read<Table<'a>> {
        self.file.part(span.at, span.length)
    }
    fn characters(&self) -> Read<Characters> {
        let span = self.need(b"cmap")?;
        let cmap = self.table(span)?;
        let mut best = None;
        for i in 0..cmap.u16(2)? {
            let platform = cmap.u16(4 + 8 * i)?;
            let encoding = cmap.u16(6 + 8 * i)?;
            if !(platform == 0 && encoding != 5 || platform == 3 && (encoding == 1 || encoding == 10)) {
                continue;
            }
            let at = cmap.u32(8 + 8 * i)?;
            let format = cmap.u16(at)?;
            let rest = Span { at: span.at + at, length: span.length - at };
            if format == 12 {
                best = Some(Characters::Groups(rest));
            }
            if format == 4 && best.is_none() {
                best = Some(Characters::Segments(rest));
            }
        }
        best.ok_or(FontError::NoCharacterMap)
    }
    fn kerning(&self) -> Read<Kerning> {
        if let Some(span) = self.find(b"GPOS") {
            let chosen = kerning_lookups(self.table(span)?)?;
            if !chosen.is_empty() {
                return Ok(Kerning::Lookups { table: span, chosen });
            }
        }
        Ok(self.find(b"kern").map_or(Kerning::None, Kerning::Pairs))
    }
}

/// One stroke of a glyph's outline
#[derive(Clone, Copy)]
pub enum Stroke {
    Line { to: V2 },
    Quadratic { pull: V2, to: V2 },
}

#[derive(Clone)]
pub struct Contour {
    pub start: V2,
    pub strokes: Vec<Stroke>,
}

struct GlyphPoint {
    at: V2,
    on: bool,
    last: bool,
}

const MOST_GLYPH_POINTS: usize = 20_000;

impl Font {
    pub fn parse(data: Vec<u8>) -> Result<Font, Fault> {
        let d = Directory::read(&data)?;
        let head = d.table(d.need(b"head")?)?;
        let units = head.u16(18)?;
        if head.u32(12)? != 0x5f0f_3cf5 || !(16..=16384).contains(&units) {
            return Err(FontError::Broken.into());
        }
        let glyph_count = d.table(d.need(b"maxp")?)?.u16(4)?;
        let hhea = d.table(d.need(b"hhea")?)?;
        let advances = d.need(b"hmtx")?;
        let advance_count = hhea.u16(34)?;
        if glyph_count == 0 || advance_count == 0 || advance_count > glyph_count {
            return Err(FontError::Broken.into());
        }
        if advances.length < 4 * advance_count {
            return Err(FontError::Truncated.into());
        }
        let glyphs = d.find(b"glyf").ok_or(Fault::NotPorted("fonts with CFF outlines"))?;
        let places = d.need(b"loca")?;
        let long_places = match head.u16(50)? {
            0 => false,
            1 => true,
            _ => return Err(FontError::Broken.into()),
        };
        if places.length < (glyph_count + 1) * if long_places { 4 } else { 2 } {
            return Err(FontError::Truncated.into());
        }
        let characters = d.characters()?;
        let kerning = d.kerning()?;
        Ok(Font { data, units, glyph_count, advances, advance_count, characters, places, long_places, glyphs, kerning })
    }
    fn table(&self, span: Span) -> Read<Table<'_>> {
        Table { bytes: &self.data }.part(span.at, span.length)
    }
    pub fn glyph(&self, character: char) -> Read<usize> {
        let c = character as usize;
        let glyph = match self.characters {
            Characters::Segments(span) => font_segment(self.table(span)?, c)?,
            Characters::Groups(span) => font_group(self.table(span)?, c)?,
        };
        if glyph >= self.glyph_count { Err(FontError::StrayGlyph) } else { Ok(glyph) }
    }
    pub fn advance(&self, glyph: usize) -> Read<usize> {
        self.table(self.advances)?.u16(4 * glyph.min(self.advance_count - 1))
    }
    pub fn contours(&self, glyph: usize) -> Result<Vec<Contour>, Fault> {
        let t = self.glyph_data(glyph)?;
        if t.bytes.is_empty() {
            return Ok(vec![]);
        }
        let count = usize::try_from(t.i16(0)?).map_err(|_| Fault::NotPorted("glyphs made of other glyphs"))?;
        Ok(glyph_contours(&simple_points(t, count)?)?)
    }
    fn glyph_data(&self, glyph: usize) -> Read<Table<'_>> {
        if glyph >= self.glyph_count {
            return Err(FontError::StrayGlyph);
        }
        let t = self.table(self.places)?;
        let (from, to) = if self.long_places {
            (t.u32(4 * glyph)?, t.u32(4 * glyph + 4)?)
        } else {
            (2 * t.u16(2 * glyph)?, 2 * t.u16(2 * glyph + 2)?)
        };
        if to < from {
            return Err(FontError::Broken);
        }
        self.table(self.glyphs)?.part(from, to - from)
    }
    pub fn kerning(&self, left: usize, right: usize) -> Read<i64> {
        match &self.kerning {
            Kerning::None => Ok(0),
            Kerning::Pairs(span) => kerning_pairs(self.table(*span)?, left, right),
            Kerning::Lookups { table, chosen } => {
                let lookups = self.table(*table)?.follow(8)?;
                let count = lookups.u16(0)?;
                let mut sum = 0;
                for &i in chosen {
                    if i >= count {
                        return Err(FontError::Broken);
                    }
                    sum += kerning_lookup(lookups.follow(2 + 2 * i)?, left, right)?;
                }
                Ok(sum)
            }
        }
    }
}

fn font_segment(t: Table, c: usize) -> Read<usize> {
    if c > 0xffff {
        return Ok(0);
    }
    let twice = t.u16(6)?;
    if !twice.is_multiple_of(2) {
        return Err(FontError::Broken);
    }
    for i in 0..twice / 2 {
        if c > t.u16(14 + 2 * i)? {
            continue;
        }
        let start = t.u16(16 + twice + 2 * i)?;
        if c < start {
            return Ok(0);
        }
        let delta = t.u16(16 + 2 * twice + 2 * i)?;
        let offset_at = 16 + 3 * twice + 2 * i;
        let offset = t.u16(offset_at)?;
        if offset == 0 || offset == 0xffff {
            return Ok((c + delta) % 65536);
        }
        let glyph = t.u16(offset_at + offset + 2 * (c - start))?;
        return Ok(if glyph == 0 { 0 } else { (glyph + delta) % 65536 });
    }
    Ok(0)
}

fn font_group(t: Table, c: usize) -> Read<usize> {
    let mut low = 0;
    let mut high = t.u32(12)?;
    while low < high {
        let middle = (low + high) / 2;
        let start = t.u32(16 + 12 * middle)?;
        if c < start {
            high = middle;
        } else if c > t.u32(20 + 12 * middle)? {
            low = middle + 1;
        } else {
            return Ok(t.u32(24 + 12 * middle)? + c - start);
        }
    }
    Ok(0)
}

fn simple_points(t: Table, contours: usize) -> Read<Vec<GlyphPoint>> {
    if contours == 0 {
        return Ok(vec![]);
    }
    let mut ends: Vec<usize> = vec![];
    for i in 0..contours {
        let end = t.u16(10 + 2 * i)?;
        if ends.last().is_some_and(|&last| end <= last) {
            return Err(FontError::Broken);
        }
        ends.push(end);
    }
    let count = ends[contours - 1] + 1;
    if count > MOST_GLYPH_POINTS {
        return Err(FontError::TooComplex);
    }
    let mut at = 12 + 2 * contours + t.u16(10 + 2 * contours)?;
    let mut flags = vec![];
    while flags.len() < count {
        let flag = t.u8(at)?;
        at += 1;
        flags.push(flag);
        if flag & 8 != 0 {
            flags.extend(std::iter::repeat_n(flag, t.u8(at)?));
            at += 1;
        }
    }
    if flags.len() != count {
        return Err(FontError::Broken);
    }
    let xs = coordinates(t, &mut at, &flags, 0x02, 0x10)?;
    let ys = coordinates(t, &mut at, &flags, 0x04, 0x20)?;
    let mut contour = 0;
    let mut points = vec![];
    for i in 0..count {
        let last = i == ends[contour];
        points.push(GlyphPoint { at: v2(xs[i] as f64, ys[i] as f64), on: flags[i] & 1 != 0, last });
        contour += usize::from(last);
    }
    Ok(points)
}

fn coordinates(t: Table, at: &mut usize, flags: &[usize], short: usize, same: usize) -> Read<Vec<i64>> {
    let mut all = vec![];
    let mut now = 0;
    for flag in flags {
        if flag & short != 0 {
            let step = t.u8(*at)? as i64;
            now += if flag & same != 0 { step } else { -step };
            *at += 1;
        } else if flag & same == 0 {
            now += t.i16(*at)?;
            *at += 2;
        }
        all.push(now);
    }
    Ok(all)
}

fn glyph_contours(points: &[GlyphPoint]) -> Read<Vec<Contour>> {
    let middle = |a: V2, b: V2| a.plus(b).times(0.5);
    let mut all = vec![];
    let mut from = 0;
    for end in 0..points.len() {
        if !points[end].last {
            continue;
        }
        let own = &points[from..=end];
        let n = own.len();
        let (first, last) = (&own[0], &own[n - 1]);
        let start = if first.on {
            first.at
        } else if last.on {
            last.at
        } else {
            middle(first.at, last.at)
        };
        let mut strokes = vec![];
        for (i, p) in own.iter().enumerate() {
            if p.on {
                if i > 0 && own[i - 1].on {
                    strokes.push(Stroke::Line { to: p.at });
                }
            } else {
                let next = &own[(i + 1) % n];
                strokes
                    .push(Stroke::Quadratic { pull: p.at, to: if next.on { next.at } else { middle(p.at, next.at) } });
            }
        }
        all.push(Contour { start, strokes });
        from = end + 1;
    }
    if from == points.len() { Ok(all) } else { Err(FontError::Broken) }
}

const MOST_KERNING_LOOKUPS: usize = 128;
const MOST_KERNING_SUBTABLES: usize = 512;

fn kerning_lookups(t: Table) -> Read<Vec<usize>> {
    if t.u16(0)? != 1 {
        return Err(FontError::Broken);
    }
    let scripts = t.follow(4)?;
    let features = t.follow(6)?;
    let feature_count = features.u16(0)?;
    let mut chosen = vec![];
    for wanted in [b"latn", b"DFLT"] {
        for i in 0..scripts.u16(0)? {
            if scripts.u32(2 + 6 * i)? != tag(wanted) {
                continue;
            }
            let script = scripts.follow(6 + 6 * i)?;
            if script.u16(0)? == 0 {
                return Ok(chosen);
            }
            let language = script.follow(0)?;
            for k in 0..language.u16(4)? {
                let number = language.u16(6 + 2 * k)?;
                if number >= feature_count {
                    return Err(FontError::Broken);
                }
                if features.u32(2 + 6 * number)? != tag(b"kern") {
                    continue;
                }
                let feature = features.follow(6 + 6 * number)?;
                if chosen.len() + feature.u16(2)? > MOST_KERNING_LOOKUPS {
                    return Err(FontError::TooComplex);
                }
                for m in 0..feature.u16(2)? {
                    chosen.push(feature.u16(4 + 2 * m)?);
                }
            }
            chosen.sort();
            chosen.dedup();
            return Ok(chosen);
        }
    }
    Ok(chosen)
}

fn kerning_lookup(lookup: Table, left: usize, right: usize) -> Read<i64> {
    if lookup.u16(4)? > MOST_KERNING_SUBTABLES {
        return Err(FontError::TooComplex);
    }
    for i in 0..lookup.u16(4)? {
        let mut kind = lookup.u16(0)?;
        let mut sub = lookup.follow(6 + 2 * i)?;
        if kind == 9 {
            kind = sub.u16(2)?;
            sub = sub.tail(sub.u32(4)?)?;
        }
        if kind != 2 {
            continue;
        }
        if let Some(by) = kerning_adjustment(sub, left, right)? {
            return Ok(by);
        }
    }
    Ok(0)
}

fn adjustment_size(format: usize) -> usize {
    2 * (format & 0xff).count_ones() as usize
}

fn adjusted_width(t: Table, at: usize, format: usize) -> Read<i64> {
    if format & 4 == 0 { Ok(0) } else { t.i16(at + adjustment_size(format & 3)) }
}

/// The last entry whose key is not above the wanted one
fn search(t: Table, at: usize, count: usize, step: usize, long_key: bool, wanted: usize) -> Read<Option<usize>> {
    let mut low = 0;
    let mut high = count;
    while low < high {
        let middle = (low + high) / 2;
        let key = if long_key { t.u32(at + step * middle)? } else { t.u16(at + step * middle)? };
        if key <= wanted {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    Ok(if low == 0 { None } else { Some(at + step * (low - 1)) })
}

fn kerning_adjustment(t: Table, left: usize, right: usize) -> Read<Option<i64>> {
    let Some(place) = kerning_coverage(t.follow(2)?, left)? else { return Ok(None) };
    let first = t.u16(4)?;
    let step = adjustment_size(first) + adjustment_size(t.u16(6)?);
    match t.u16(0)? {
        1 => {
            if place >= t.u16(8)? {
                return Err(FontError::Broken);
            }
            let pairs = t.follow(10 + 2 * place)?;
            let Some(at) = search(pairs, 2, pairs.u16(0)?, 2 + step, false, right)? else { return Ok(None) };
            if pairs.u16(at)? != right {
                return Ok(None);
            }
            Ok(Some(adjusted_width(pairs, at + 2, first)?))
        }
        2 => {
            let a = kerning_class(t.follow(8)?, left)?;
            let b = kerning_class(t.follow(10)?, right)?;
            let columns = t.u16(14)?;
            if a >= t.u16(12)? || b >= columns {
                return Ok(None);
            }
            Ok(Some(adjusted_width(t, 16 + (a * columns + b) * step, first)?))
        }
        _ => Err(FontError::Broken),
    }
}

fn kerning_range(t: Table, glyph: usize) -> Read<Option<usize>> {
    let Some(entry) = search(t, 4, t.u16(2)?, 6, false, glyph)? else { return Ok(None) };
    Ok(if glyph > t.u16(entry + 2)? { None } else { Some(entry) })
}

fn kerning_coverage(t: Table, glyph: usize) -> Read<Option<usize>> {
    match t.u16(0)? {
        1 => {
            let Some(entry) = search(t, 4, t.u16(2)?, 2, false, glyph)? else { return Ok(None) };
            Ok(if t.u16(entry)? != glyph { None } else { Some((entry - 4) / 2) })
        }
        2 => {
            let Some(entry) = kerning_range(t, glyph)? else { return Ok(None) };
            Ok(Some(t.u16(entry + 4)? + glyph - t.u16(entry)?))
        }
        _ => Err(FontError::Broken),
    }
}

fn kerning_class(t: Table, glyph: usize) -> Read<usize> {
    match t.u16(0)? {
        1 => {
            let first = t.u16(2)?;
            if glyph < first || glyph - first >= t.u16(4)? { Ok(0) } else { t.u16(6 + 2 * (glyph - first)) }
        }
        2 => match kerning_range(t, glyph)? {
            Some(entry) => t.u16(entry + 4),
            None => Ok(0),
        },
        _ => Err(FontError::Broken),
    }
}

fn kerning_pairs(t: Table, left: usize, right: usize) -> Read<i64> {
    let apple = t.u16(0)? == 1;
    let count = if apple { t.u32(4)? } else { t.u16(2)? };
    let mut at = if apple { 8 } else { 4 };
    let mut sum = 0;
    for i in 0..count {
        let length = if apple { t.u32(at)? } else { t.u16(at + 2)? };
        let coverage = t.u16(at + 4)?;
        let header = if apple { 8 } else { 6 };
        let wanted = if apple { coverage & 0xe0ff == 0 } else { coverage & 0xff07 == 1 };
        if wanted {
            let key = left * 65536 + right;
            if let Some(pair) = search(t, at + header + 8, t.u16(at + header)?, 6, true, key)?
                && t.u32(pair)? == key
            {
                sum += t.i16(pair + 4)?;
            }
        }
        if length < header {
            return Err(FontError::Broken);
        }
        if i + 1 < count {
            at += length;
        }
    }
    Ok(sum)
}
