//! Pictures as heights

use std::sync::Arc;

use feruscad_files::{PictureChannel, PictureError, PictureHeights, read_height_picture};

use crate::fault::{Fault, FaultCode, Result};

/// Heights from 0 to 1 that a picture gives, black as 0 and white as 1
#[derive(Clone, Debug, PartialEq)]
pub struct HeightPicture(Arc<PictureHeights>);

impl HeightPicture {
    /// A PNG picture of at least 2 x 2 pixels
    ///
    /// One in color needs a `channel` that says what of it counts, and transparent pixels are
    /// refused, since nobody can tell their height
    pub fn png(bytes: &[u8], channel: PictureChannel) -> Result<Self> {
        let read = read_height_picture(bytes, channel);
        read.map(|p| Self(Arc::new(p))).map_err(unread)
    }

    /// How many heights a row has
    pub fn columns(&self) -> usize {
        self.0.columns()
    }

    /// The rows from the top of the picture, each from left to right
    pub fn rows(&self) -> impl ExactSizeIterator<Item = &[f64]> {
        self.0.rows()
    }
}

fn unread(e: PictureError) -> Fault {
    let (code, hint) = match e {
        PictureError::TooLarge => (FaultCode::FileTooLarge, "scale the picture down"),
        PictureError::TooSmall => (FaultCode::EmptyFile, "use at least 2 x 2 pixels"),
        PictureError::Transparent { .. } => (
            FaultCode::UnreadContent,
            "put the picture on a plain background first",
        ),
        PictureError::NotGray { .. } => (
            FaultCode::UnreadContent,
            "save it in gray, or say which channel counts, such as `Brightness`",
        ),
        PictureError::Unreadable => (FaultCode::BadFile, "save it again as PNG"),
    };
    Fault::new(code, "height picture", e.to_string()).hint(hint)
}
