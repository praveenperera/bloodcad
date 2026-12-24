//! Elements of an XML file in order

use std::borrow::Cow;

use quick_xml::errors::{Error, IllFormedError, SyntaxError};
use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::attributes::Attribute;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::error::{ImportError, ImportErrorKind};
use crate::text::number;

/// Most elements inside each other
const MOST_DEPTH: usize = 200;
/// Most attributes of one element. Finding doubled ones takes time that grows with the square
const MOST_ATTRIBUTES: usize = 256;

/// Walks the elements of an XML file, and checks that they nest
pub(crate) struct Walk<'a> {
    text: &'a str,
    reader: Reader<&'a [u8]>,
    /// Local names of the open elements one after the other, the last one innermost
    names: String,
    /// Where each of them starts
    starts: Vec<usize>,
    stage: Stage,
    /// The line of the last element, and the bytes before it
    line: usize,
    counted: usize,
    /// Some text other than blanks came since the last element started
    has_said: bool,
    /// Style sheets in files of their own, which the top of the file names
    linked: usize,
    /// The top of the file gives names to texts of its own, as Illustrator writes them. They are not
    /// put in, so an attribute that uses one is refused once something asks for it
    declares: bool,
}

/// How far a walk is
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Before the outermost element
    Before,
    /// Inside of it
    Inside,
    /// In an element without content, which closes at once
    Empty,
    /// Behind the outermost element, where only comments may stand
    After,
}

/// The next thing in a file
pub(crate) enum Step<'a> {
    /// The start of an element, which is already the innermost open one
    Open(Element<'a>),
    /// The end of an element, which is no longer open
    Close {
        /// Some text other than blanks came since the last element started
        has_said: bool,
    },
    End,
}

/// The start of an element
pub(crate) struct Element<'a> {
    tag: BytesStart<'a>,
    line: usize,
}

impl<'a> Walk<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        let mut reader = Reader::from_str(text);
        reader.config_mut().check_comments = true;
        Self {
            text,
            reader,
            names: String::new(),
            starts: Vec::new(),
            stage: Stage::Before,
            line: 1,
            counted: 0,
            has_said: false,
            linked: 0,
            declares: false,
        }
    }

    /// Whether the text had no element at all, once it is at its end
    pub(crate) fn is_blank(&self) -> bool {
        self.stage == Stage::Before
    }

    /// Number of open elements
    pub(crate) fn depth(&self) -> usize {
        self.starts.len()
    }

    /// Whether the innermost open elements have these names, the last one innermost
    pub(crate) fn is_inside(&self, names: &[&str]) -> bool {
        let mut end = self.names.len();
        let mut starts = self.starts.iter().rev();
        names.iter().rev().all(|&name| {
            starts.next().is_some_and(|&start| {
                let open = &self.names[start..end];
                end = start;
                open == name
            })
        })
    }

    pub(crate) fn linked(&self) -> usize {
        self.linked
    }

    pub(crate) fn fault(&self, kind: ImportErrorKind) -> ImportError {
        kind.on_line(self.line)
    }

    /// Counts lines up to a place
    fn go_to(&mut self, at: usize) {
        let passed = &self.text.as_bytes()[self.counted..at.clamp(self.counted, self.text.len())];
        self.line += passed.iter().filter(|&&b| b == b'\n').count();
        self.counted += passed.len();
    }

    fn close(&mut self) -> Step<'a> {
        if let Some(start) = self.starts.pop() {
            self.names.truncate(start);
        }
        self.stage = if self.starts.is_empty() {
            Stage::After
        } else {
            Stage::Inside
        };
        Step::Close {
            has_said: self.has_said,
        }
    }

    fn open(&mut self, tag: BytesStart<'a>, stage: Stage) -> Result<Step<'a>, ImportError> {
        if self.stage == Stage::After {
            return Err(self.fault(ImportErrorKind::BadSyntax));
        }
        if self.starts.len() == MOST_DEPTH {
            return Err(self.fault(ImportErrorKind::TooDeep { most: MOST_DEPTH }));
        }
        if !is_name(tag.name().into_inner()) || !are_apart(tag.attributes_raw()) {
            return Err(self.fault(ImportErrorKind::BadSyntax));
        }
        for (i, attribute) in tag.attributes().enumerate() {
            if i == MOST_ATTRIBUTES {
                let most = MOST_ATTRIBUTES;
                return Err(self.fault(ImportErrorKind::TooMany { most }));
            }
            if !attribute.is_ok_and(|a| is_well_formed(&a, self.declares)) {
                return Err(self.fault(ImportErrorKind::BadSyntax));
            }
        }
        self.starts.push(self.names.len());
        self.names.push_str(tag.local_name().as_ref());
        self.stage = stage;
        self.has_said = false;
        let line = self.line;
        Ok(Step::Open(Element { tag, line }))
    }

    fn say(&mut self, text: &str) -> Result<(), ImportError> {
        if text.trim_ascii().is_empty() {
            return Ok(());
        }
        if self.stage != Stage::Inside {
            return Err(self.fault(ImportErrorKind::BadSyntax));
        }
        self.has_said = true;
        Ok(())
    }

    /// The next start or end of an element
    pub(crate) fn next(&mut self) -> Result<Step<'a>, ImportError> {
        if self.stage == Stage::Empty {
            return Ok(self.close());
        }
        loop {
            let start = self.reader.buffer_position() as usize;
            let event = self.reader.read_event();
            self.go_to(match event {
                Ok(_) => start,
                Err(_) => self.reader.error_position() as usize,
            });
            let event = event.map_err(|e| {
                // a tag without its end swallows all that follows, so another one shows that the
                // file goes on
                let at = self.reader.error_position() as usize;
                let goes_on = self.text.get(at + 1..).is_some_and(|s| s.contains('<'));
                self.fault(kind_of(&e, goes_on))
            })?;
            let passed = &self.text.as_bytes()[start..self.reader.buffer_position() as usize];
            if passed.iter().any(is_forbidden) {
                return Err(self.fault(ImportErrorKind::BadSyntax));
            }
            match event {
                Event::Start(tag) => return self.open(tag, Stage::Inside),
                Event::Empty(tag) => return self.open(tag, Stage::Empty),
                Event::End(_) => return Ok(self.close()),
                // the end of a part that never started
                Event::Text(text) if text.contains("]]>") => {
                    return Err(self.fault(ImportErrorKind::BadSyntax));
                }
                Event::Text(text) => self.say(&text)?,
                Event::CData(text) => self.say(&text)?,
                // a letter by its number or name, such as &amp;
                Event::GeneralRef(letter) => {
                    let is_known = letter.is_char_ref()
                        && matches!(letter.resolve_char_ref(), Ok(Some(_)))
                        || resolve_xml_entity(&letter).is_some()
                        || self.declares && is_name(&letter);
                    if !is_known {
                        return Err(self.fault(ImportErrorKind::BadSyntax));
                    }
                    self.say("&")?;
                }
                Event::PI(p) if !is_name(p.target()) => {
                    return Err(self.fault(ImportErrorKind::BadSyntax));
                }
                Event::PI(p) => self.linked += usize::from(p.target() == "xml-stylesheet"),
                Event::DocType(top) => self.declares |= top.contains("<!ENTITY"),
                Event::Decl(_) | Event::Comment(_) => {}
                Event::Eof if self.starts.is_empty() => return Ok(Step::End),
                Event::Eof => return Err(self.fault(ImportErrorKind::Truncated)),
            }
        }
    }
}

/// Whether an element or attribute may have this name. Letters outside of ASCII all pass
fn is_name(name: &str) -> bool {
    let is_first = |c: char| c.is_ascii_alphabetic() || matches!(c, '_' | ':') || !c.is_ascii();
    name.starts_with(is_first)
        && name
            .chars()
            .all(|c| is_first(c) || c.is_ascii_digit() || matches!(c, '-' | '.'))
}

/// Whether blanks part the attributes. Every one of them has to have its quotes
fn are_apart(mut attributes: &str) -> bool {
    while let Some(open) = attributes.find(['"', '\'']) {
        let (quote, rest) = attributes[open..].split_at(1);
        let Some(close) = rest.find(quote) else {
            return false;
        };
        attributes = &rest[close + 1..];
        if !attributes.is_empty() && !attributes.starts_with([' ', '\t', '\r', '\n']) {
            return false;
        }
    }
    true
}

/// Control characters, which XML allows nowhere
fn is_forbidden(b: &u8) -> bool {
    *b < b' ' && !matches!(b, b'\t' | b'\r' | b'\n')
}

/// What the parser lets pass although XML forbids it. A lost quote would otherwise swallow the next
/// element without a word
fn is_well_formed(a: &Attribute, declares: bool) -> bool {
    is_name(a.key.as_ref())
        && !a.value.contains('<')
        && (declares
            || !a.value.contains('&')
            || a.normalized_value(XmlVersion::Implicit1_0).is_ok())
}

fn kind_of(e: &Error, goes_on: bool) -> ImportErrorKind {
    use SyntaxError::{
        InvalidBangMarkup, UnclosedDoubleQuotedAttributeValue, UnclosedSingleQuotedAttributeValue,
        UnclosedTag,
    };
    let is_cut_off = match e {
        Error::Syntax(InvalidBangMarkup) => false,
        Error::Syntax(
            UnclosedTag | UnclosedSingleQuotedAttributeValue | UnclosedDoubleQuotedAttributeValue,
        ) => !goes_on,
        Error::Syntax(_) | Error::IllFormed(IllFormedError::MissingEndTag(_)) => true,
        _ => false,
    };
    if is_cut_off {
        ImportErrorKind::Truncated
    } else {
        ImportErrorKind::BadSyntax
    }
}

impl Element<'_> {
    /// Its name without a prefix
    pub(crate) fn name(&self) -> &str {
        self.tag.local_name().into_inner()
    }

    pub(crate) fn line(&self) -> usize {
        self.line
    }

    pub(crate) fn fault(&self, kind: ImportErrorKind) -> ImportError {
        kind.on_line(self.line)
    }

    /// The text of an attribute, by its name with its prefix
    pub(crate) fn text(&self, name: &str) -> Result<Option<Cow<'_, str>>, ImportError> {
        self.value(|key| key == name)
    }

    fn value(&self, is_wanted: impl Fn(&str) -> bool) -> Result<Option<Cow<'_, str>>, ImportError> {
        // the walk has checked them all
        let mut all = self.tag.attributes();
        let own = all.with_checks(false).flatten();
        let mut own = own.filter(|a| is_wanted(a.key.as_ref()));
        let value = own
            .next()
            .map(|a| a.normalized_value(XmlVersion::Implicit1_0));
        value
            .transpose()
            .map_err(|_| self.fault(ImportErrorKind::BadSyntax))
    }

    /// The text of the first attribute with this name behind any prefix, as each file chooses its own
    pub(crate) fn local_text(&self, name: &str) -> Result<Option<Cow<'_, str>>, ImportError> {
        self.value(|key| key.rsplit(':').next() == Some(name))
    }

    /// A number that has to be there
    pub(crate) fn number(&self, name: &str) -> Result<f64, ImportError> {
        let x = self
            .text(name)?
            .and_then(|text| number(text.trim_ascii().as_bytes()));
        x.ok_or_else(|| self.fault(ImportErrorKind::BadNumber))
    }

    /// A number from 0 up that has to be there
    pub(crate) fn index(&self, name: &str) -> Result<usize, ImportError> {
        self.count(name)?
            .ok_or_else(|| self.fault(ImportErrorKind::BadNumber))
    }

    /// A number from 0 up that may be missing
    pub(crate) fn count(&self, name: &str) -> Result<Option<usize>, ImportError> {
        let Some(text) = self.text(name)? else {
            return Ok(None);
        };
        whole(text.trim_ascii())
            .map(Some)
            .ok_or_else(|| self.fault(ImportErrorKind::BadNumber))
    }
}

/// A number from 0 up with at most 10 digits
fn whole(word: &str) -> Option<usize> {
    let is_good = (1..=10).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_digit());
    if is_good { word.parse().ok() } else { None }
}
