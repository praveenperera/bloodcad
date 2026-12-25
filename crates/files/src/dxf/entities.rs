//! The entities of a DXF file, which are lists of codes and values

use std::ops::Range;

use crate::error::{ImportError, ImportErrorKind};
use crate::text::{lines, number};
use crate::unit::{Scale, ScaleSource};

/// Most entities, and most groups of all of them
const MOST_GROUPS: usize = 4_000_000;

/// A code and its value
#[derive(Clone, Copy, Debug)]
pub(super) struct Group<'a> {
    pub(super) code: u32,
    /// Without blanks around it
    pub(super) value: &'a [u8],
    /// The line of the value
    line: usize,
}

impl Group<'_> {
    pub(super) fn fault(self, kind: ImportErrorKind) -> ImportError {
        kind.on_line(self.line)
    }

    pub(super) fn number(self) -> Result<f64, ImportError> {
        number(self.value).ok_or(self.fault(ImportErrorKind::BadNumber))
    }

    fn count(self) -> Result<u32, ImportError> {
        code(self.value).ok_or(self.fault(ImportErrorKind::BadNumber))
    }
}

/// One entity with its groups
#[derive(Clone, Copy, Debug)]
pub(super) struct Entity<'a> {
    pub(super) kind: &'a [u8],
    line: usize,
    pub(super) groups: &'a [Group<'a>],
}

impl<'a> Entity<'a> {
    pub(super) fn fault(self, kind: ImportErrorKind) -> ImportError {
        kind.on_line(self.line)
    }

    /// The first group with a code
    pub(super) fn group(self, code: u32) -> Option<Group<'a>> {
        self.groups.iter().copied().find(|g| g.code == code)
    }

    /// A whole number, if it is there
    pub(super) fn count(self, code: u32) -> Result<Option<u32>, ImportError> {
        self.group(code).map(Group::count).transpose()
    }

    /// A number that has to be there
    pub(super) fn number(self, code: u32) -> Result<f64, ImportError> {
        let g = self.group(code);
        g.ok_or(self.fault(ImportErrorKind::BadNumber))?.number()
    }

    /// A number that DXF gives a value to when it is missing
    pub(super) fn number_or(self, code: u32, other: f64) -> Result<f64, ImportError> {
        self.group(code).map_or(Ok(other), Group::number)
    }

    /// All numbers with one code, in order
    pub(super) fn numbers(self, code: u32) -> Result<Vec<f64>, ImportError> {
        let own = self.groups.iter().filter(|g| g.code == code);
        own.map(|g| g.number()).collect()
    }
}

/// Where in the file a group stands
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    /// Between two sections
    None,
    /// Before the name of a section
    Starting,
    Header,
    Entities,
    /// One that says nothing about outlines, such as the blocks
    Other,
}

/// The kind of an entity, its line and its groups
#[derive(Clone, Debug)]
struct Head<'a> {
    kind: &'a [u8],
    line: usize,
    groups: Range<usize>,
}

/// All entities of a file in order, and its unit
#[derive(Debug)]
pub(super) struct Entities<'a> {
    heads: Vec<Head<'a>>,
    groups: Vec<Group<'a>>,
    /// The code of the unit
    unit: Option<Group<'a>>,
}

impl<'a> Entities<'a> {
    pub(super) fn read(data: &'a [u8]) -> Result<Self, ImportError> {
        let mut out = Self {
            heads: Vec::new(),
            groups: Vec::new(),
            unit: None,
        };
        let mut section = Section::None;
        // whether the variable of the header that is open has the unit
        let mut is_unit = false;
        let mut line = 0;
        let mut rows = lines(data).peekable();
        while let Some(word) = rows.next() {
            line += 1;
            let word = word.trim_ascii();
            if word.is_empty() && rows.peek().is_none() {
                break;
            }
            let bad = ImportErrorKind::BadNumber.on_line(line);
            let code = code(word).ok_or(bad)?;
            let cut_off = ImportErrorKind::Truncated.on_line(line);
            let value = rows.next().ok_or(cut_off)?.trim_ascii();
            line += 1;
            let g = Group { code, value, line };
            match (code, section) {
                (0, _) => match value {
                    b"EOF" => return Ok(out),
                    b"SECTION" => section = Section::Starting,
                    b"ENDSEC" if section != Section::Starting => section = Section::None,
                    _ if section == Section::Entities => {
                        if out.heads.len() == MOST_GROUPS {
                            return Err(g.fault(ImportErrorKind::TooMany { most: MOST_GROUPS }));
                        }
                        out.heads.push(Head {
                            kind: value,
                            line,
                            groups: out.groups.len()..out.groups.len(),
                        });
                    }
                    _ => {}
                },
                (2, Section::Starting) => {
                    section = match value {
                        b"HEADER" => Section::Header,
                        b"ENTITIES" => Section::Entities,
                        _ => Section::Other,
                    }
                }
                (_, Section::Starting) => return Err(g.fault(ImportErrorKind::BadSyntax)),
                (9, Section::Header) => is_unit = value == b"$INSUNITS",
                (70, Section::Header) if is_unit => {
                    g.count()?;
                    out.unit = Some(g);
                }
                // a comment may stand anywhere
                (999, Section::Entities) => {}
                (_, Section::Entities) => {
                    if out.heads.is_empty() {
                        return Err(g.fault(ImportErrorKind::BadSyntax));
                    }
                    if out.groups.len() == MOST_GROUPS {
                        return Err(g.fault(ImportErrorKind::TooMany { most: MOST_GROUPS }));
                    }
                    out.groups.push(g);
                    let last = out.heads.len() - 1;
                    out.heads[last].groups.end = out.groups.len();
                }
                (_, Section::None | Section::Header | Section::Other) => {}
            }
        }
        // a whole file ends with EOF
        let cut_off = ImportErrorKind::Truncated;
        Err(if line == 0 {
            cut_off.into()
        } else {
            cut_off.on_line(line)
        })
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = Entity<'_>> {
        self.heads.iter().map(|h| Entity {
            kind: h.kind,
            line: h.line,
            groups: &self.groups[h.groups.clone()],
        })
    }

    /// What the file says about its unit in `$INSUNITS`
    pub(super) fn scale(&self) -> Result<Scale, ImportError> {
        let Some(unit) = self.unit else {
            return Ok(Scale::ASSUMED);
        };
        let millimeters = match unit.count()? {
            // the file says itself that it has none
            0 => return Ok(Scale::ASSUMED),
            1 => 25.4,
            2 => 304.8,
            4 => 1.0,
            5 => 10.0,
            6 => 1000.0,
            8 => 0.000_025_4,
            9 => 0.0254,
            10 => 914.4,
            13 => 0.001,
            14 => 100.0,
            _ => return Err(unit.fault(ImportErrorKind::BadUnit)),
        };
        Ok(Scale {
            millimeters,
            source: ScaleSource::File,
        })
    }
}

/// A small number from 0 up
fn code(word: &[u8]) -> Option<u32> {
    if word.is_empty() || word.len() > 9 {
        return None;
    }
    word.iter().try_fold(0, |n, b| {
        b.is_ascii_digit().then(|| 10 * n + u32::from(b - b'0'))
    })
}
