//! Whether a tag, the programs and the text of a release are about the same version

use std::fs::read_to_string;
use std::path::Path;

use crate::fault::Fault;

/// The version of the workspace, which each program prints
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Refuses a tag or a text of another version. The text begins with a line such as `# 0.1.0`, so nobody can publish the one of
/// the last release again
pub fn check_version(version: &str, tag: Option<&str>, text: &Path) -> Result<(), Fault> {
    if let Some(tag) = tag
        && tag != format!("v{version}")
    {
        return Err(Fault::Tag {
            tag: tag.to_owned(),
            version: version.to_owned(),
        });
    }
    let said = read_to_string(text).map_err(Fault::io(text))?;
    let first = said.lines().next().unwrap_or_default().trim_end();
    if first == format!("# {version}") {
        Ok(())
    } else {
        Err(Fault::Text {
            path: text.to_owned(),
            first: first.to_owned(),
            version: version.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_and_a_text_of_another_version_are_refused() {
        let folder = tempfile::tempdir().expect("a folder");
        let text = folder.path().join("text.md");
        std::fs::write(&text, "# 1.2.0\r\n\nNew things\n").expect("a file");
        let check = |version, tag| check_version(version, tag, &text).map_err(|e| e.to_string());
        assert_eq!(check("1.2.0", None), Ok(()));
        assert_eq!(check("1.2.0", Some("v1.2.0")), Ok(()));
        for tag in ["1.2.0", "v1.2", "v1.2.0-rc.1", "v1.2.1", "v", ""] {
            let said = check("1.2.0", Some(tag)).expect_err(tag);
            assert_eq!(
                said,
                format!("the tag {tag} is not v1.2.0, the version in Cargo.toml")
            );
        }
        let said = check("1.2.1", Some("v1.2.1")).expect_err("a text of 1.2.0");
        assert!(
            said.contains("begins with \"# 1.2.0\" and not with \"# 1.2.1\""),
            "{said}"
        );
        std::fs::write(&text, "").expect("a file");
        assert!(check("1.2.0", None).is_err());
        std::fs::remove_file(&text).expect("a file");
        assert!(check("1.2.0", None).is_err());
    }
}
