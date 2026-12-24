use crate::Only;
use color_eyre::eyre::Result;
use std::path::Path;
pub(crate) fn find_all(_: &Path, _: &Only, _: usize) -> Result<bool> {
    Ok(true)
}
