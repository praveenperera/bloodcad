//! Elements of an XML file in order

use std::borrow::Cow;

use quick_xml::errors::{Error, IllFormedError, SyntaxError};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::error::{ImportError, ImportErrorKind};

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
        Self {
            text,
            reader: Reader::from_str(text),
            names: String::new(),
            starts: Vec::new(),
            stage: Stage::Before,
            line: 1,
            counted: 0,
            has_said: false,
            linked: 0,
        }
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
        for (i, attribute) in tag.attributes().enumerate() {
            if i == MOST_ATTRIBUTES {
                let most = MOST_ATTRIBUTES;
                return Err(self.fault(ImportErrorKind::TooMany { most }));
            }
            attribute.map_err(|_| self.fault(ImportErrorKind::BadSyntax))?;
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
            match event.map_err(|e| self.fault(kind_of(&e)))? {
                Event::Start(tag) => return self.open(tag, Stage::Inside),
                Event::Empty(tag) => return self.open(tag, Stage::Empty),
                Event::End(_) => return Ok(self.close()),
                Event::Text(text) => self.say(&text)?,
                Event::CData(text) => self.say(&text)?,
                // a letter by its number or name, such as &amp;
                Event::GeneralRef(_) => self.say("&")?,
                Event::PI(p) => self.linked += usize::from(p.target() == "xml-stylesheet"),
                Event::Decl(_) | Event::DocType(_) | Event::Comment(_) => {}
                Event::Eof if self.starts.is_empty() => return Ok(Step::End),
                Event::Eof => return Err(self.fault(ImportErrorKind::Truncated)),
            }
        }
    }
}

fn kind_of(e: &Error) -> ImportErrorKind {
    let is_cut_off = match e {
        Error::Syntax(e) => !matches!(e, SyntaxError::InvalidBangMarkup),
        Error::IllFormed(e) => {
            matches!(
                e,
                IllFormedError::MissingEndTag(_) | IllFormedError::UnclosedReference
            )
        }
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

    pub(crate) fn fault(&self, kind: ImportErrorKind) -> ImportError {
        kind.on_line(self.line)
    }

    /// The text of an attribute, by its name with its prefix
    pub(crate) fn text(&self, name: &str) -> Result<Option<Cow<'_, str>>, ImportError> {
        // the walk has checked them all
        let mut all = self.tag.attributes();
        let own = all.with_checks(false).flatten();
        let mut own = own.filter(|a| a.key.as_ref() == name);
        let value = own
            .next()
            .map(|a| a.normalized_value(XmlVersion::Implicit1_0));
        value
            .transpose()
            .map_err(|_| self.fault(ImportErrorKind::BadSyntax))
    }
}
