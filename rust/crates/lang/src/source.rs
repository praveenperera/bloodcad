//! A source text and places in it

/// A range of bytes in one source text
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Span {
    /// First byte
    pub start: u32,
    /// One behind the last byte
    pub end: u32,
}

impl Span {
    /// Between two places in bytes
    pub fn new(start: usize, end: usize) -> Self {
        // a source is at most `Source::MOST_BYTES` long, so both fit
        Self {
            start: start as u32,
            end: end as u32,
        }
    }

    /// From the start of this one to the end of the other
    pub fn to(self, other: Self) -> Self {
        Self {
            start: self.start,
            end: other.end.max(self.start),
        }
    }

    /// The empty place behind it
    pub fn after(self) -> Self {
        Self {
            start: self.end,
            end: self.end,
        }
    }

    /// As a range to index the text with
    pub fn range(self) -> std::ops::Range<usize> {
        self.start as usize..self.end as usize
    }
}

/// A line and a column, both counted from 1. The column counts characters
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// Line
    pub line: usize,
    /// Character in the line
    pub column: usize,
}

/// One model as text, with the name that messages give it
#[derive(Clone, Debug)]
pub struct Source {
    name: String,
    text: String,
    starts: Vec<usize>,
}

impl Source {
    /// The longest text that is read
    pub const MOST_BYTES: usize = 1 << 20;

    /// Keeps the text. A name is usually the path as the caller gave it
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        Self {
            name: name.into(),
            text,
            starts,
        }
    }

    /// The name that messages give it
    pub fn name(&self) -> &str {
        &self.name
    }

    /// All of the text
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text in a span
    pub fn slice(&self, span: Span) -> &str {
        self.text.get(span.range()).unwrap_or("")
    }

    /// The line and column of a byte
    pub fn place(&self, at: u32) -> Place {
        let at = (at as usize).min(self.text.len());
        let line = self.starts.partition_point(|start| *start <= at);
        let start = self.starts[line - 1];
        let column = self.text[start..]
            .char_indices()
            .take_while(|(offset, _)| start + offset < at)
            .count()
            + 1;
        Place { line, column }
    }

    /// A line without its end, counted from 1
    pub fn line(&self, line: usize) -> &str {
        let start = self
            .starts
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(self.text.len());
        self.text[start..]
            .split('\n')
            .next()
            .unwrap_or("")
            .trim_end_matches('\r')
    }
}
