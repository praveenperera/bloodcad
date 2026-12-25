//! Files of other programs as solids and drawings
//!
//! Nobody trusts what comes in here. A file that breaks the rules of its format is a fault with the
//! line or the entry, and what a reader leaves out is counted

mod bought;
mod mesh;
mod outline;
mod picture;
mod step;

use feruscad_files::{ImportError, ImportErrorKind};

use crate::fault::{Fault, FaultCode};

pub use bought::{StepBody, StepFile};
pub use mesh::{MeshFile, ScannedPart, write_obj, write_stl_text};
pub use outline::{DrawingFile, FileOutline};
pub use picture::HeightPicture;
pub use step::{StepAssembly, WrittenStep, write_step};

/// Says why a file cannot be read, and what helps
fn refused(format: &str, e: ImportError) -> Fault {
    use ImportErrorKind as Kind;
    let (code, hint) = match e.kind {
        Kind::TooLong { .. } | Kind::TooMany { .. } | Kind::TooDeep { .. } | Kind::Repeated => (
            FaultCode::FileTooLarge,
            "export fewer objects or a coarser mesh",
        ),
        Kind::Truncated | Kind::WrongLength { .. } => {
            (FaultCode::BadFile, "copy or export the file again")
        }
        Kind::BadNumber
        | Kind::BadSyntax
        | Kind::Missing
        | Kind::BadUnit
        | Kind::Cycle
        | Kind::BadArchive
        | Kind::BadEntry => (
            FaultCode::BadFile,
            "check that this is a file of the named format, and export it again",
        ),
        Kind::ScaleTooLarge => (
            FaultCode::OutOfReach,
            "check the scale, the size of the page and the transforms in the file",
        ),
        Kind::Empty => (
            FaultCode::EmptyFile,
            "export the shapes themselves, not only references, texts or hidden layers",
        ),
        Kind::Unsupported => (
            FaultCode::UnreadContent,
            "turn it into plain lines, arcs or triangles before the export",
        ),
        Kind::OtherFile => (FaultCode::UnreadContent, "export everything into one file"),
        Kind::Compressed => (
            FaultCode::UnreadContent,
            "export without Draco or meshopt compression",
        ),
        Kind::Posed => (
            FaultCode::UnreadContent,
            "apply the pose to the mesh before the export",
        ),
        Kind::OutlinesMeet => (
            FaultCode::Touching,
            "take one shape at a time, or move the outlines apart",
        ),
        Kind::OpenOutline => (
            FaultCode::OpenOutline,
            "close the outline in the program that drew it, or take it as an open path",
        ),
        Kind::Shape(shape) => {
            let mut fault = Fault::of_shape(format, shape);
            if fault.code == FaultCode::OpenSurface || fault.code == FaultCode::Tangled {
                fault = fault.hint("take `repaired` of the part, which says what it changed");
            } else if fault.code == FaultCode::OutOfReach {
                fault = fault.hint(
                    "check the unit, which has to be above zero, and the numbers in the file",
                );
            } else if fault.hints.is_empty() {
                fault = fault
                    .hint("correct the shape in the program that drew it, and export it again");
            }
            return fault.in_file(e.place);
        }
    };
    Fault::new(code, format, e.to_string())
        .in_file(e.place)
        .hint(hint)
}
