/// Why something cannot be judged
#[derive(Debug, thiserror::Error)]
pub enum Trouble {
    /// A file or a line that says nothing usable
    #[error("{0}")]
    Unreadable(String),
    /// Something that no mesh can be made of
    #[error("{0}")]
    Shape(String),
    /// gmsh, CalculiX or Docker did not do its work
    #[error("{0}")]
    Tool(String),
    /// A mesh that CalculiX cannot solve in the memory that it gets
    #[error("too large: a mesh of {points} points, and the memory is enough for {most}")]
    TooLarge {
        /// Those of the mesh
        points: usize,
        /// Those of the largest that is sure to fit
        most: usize,
    },
    /// A result that contradicts itself, so nothing may be built on it
    #[error("{0}")]
    Contradiction(String),
    /// A file that cannot be read or written
    #[error("{path}: {why}")]
    File {
        /// The file
        path: std::path::PathBuf,
        /// What the system says
        why: std::io::Error,
    },
}
