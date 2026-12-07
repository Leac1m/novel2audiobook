use std::io::ErrorKind;

use n2a_core::ErrorCode;
use thiserror::Error;

/// Why an archive was refused as unsafe (PRD §9.10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnsafeReason {
    AbsolutePath(String),
    ParentTraversal(String),
    NulInName,
    InvalidName,
    EntryTooLarge { name: String, size: u64 },
    TotalTooLarge { size: u64 },
    CompressionRatio { name: String },
    TooManyEntries(usize),
}

impl std::fmt::Display for UnsafeReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UnsafeReason::AbsolutePath(n) => write!(f, "it contains the absolute path {n:?}"),
            UnsafeReason::ParentTraversal(n) => write!(
                f,
                "it contains the path {n:?}, which leaves the book folder"
            ),
            UnsafeReason::NulInName => f.write_str("it contains a file name with a NUL character"),
            UnsafeReason::InvalidName => {
                f.write_str("it contains a file name that is not valid text")
            }
            UnsafeReason::EntryTooLarge { name, size } => {
                write!(f, "{name:?} would expand to {size} bytes")
            }
            UnsafeReason::TotalTooLarge { size } => {
                write!(f, "it would expand to {size} bytes in total")
            }
            UnsafeReason::CompressionRatio { name } => {
                write!(f, "{name:?} is compressed suspiciously well")
            }
            UnsafeReason::TooManyEntries(n) => write!(f, "it contains {n} files"),
        }
    }
}

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum EpubError {
    #[error("this file is not a valid EPUB (it is not a readable zip archive): {0}")]
    NotAZip(String),
    #[error("this EPUB was refused because {0}")]
    Unsafe(UnsafeReason),
    #[error("this EPUB has no META-INF/container.xml")]
    MissingContainer,
    #[error("container.xml does not point to a package file")]
    NoRootfile,
    #[error("the package file {0:?} is missing from the EPUB")]
    PackageMissing(String),
    #[error("{0:?} is missing from the EPUB")]
    EntryMissing(String),
    #[error("could not read {file}: {message}")]
    Xml { file: String, message: String },
    #[error("the EPUB package is invalid: {0}")]
    Invalid(String),
    #[error("could not read the file: {0}")]
    Io(String, ErrorKind),
}

impl EpubError {
    /// The stable code shown to the UI.
    pub fn code(&self) -> ErrorCode {
        match self {
            EpubError::NotAZip(_) => ErrorCode::EpubInvalidArchive,
            EpubError::Unsafe(UnsafeReason::EntryTooLarge { .. })
            | EpubError::Unsafe(UnsafeReason::TotalTooLarge { .. })
            | EpubError::Unsafe(UnsafeReason::CompressionRatio { .. })
            | EpubError::Unsafe(UnsafeReason::TooManyEntries(_)) => ErrorCode::EpubTooLarge,
            EpubError::Unsafe(_) => ErrorCode::EpubUnsafePath,
            EpubError::MissingContainer
            | EpubError::NoRootfile
            | EpubError::PackageMissing(_)
            | EpubError::EntryMissing(_) => ErrorCode::EpubNoPackage,
            EpubError::Xml { .. } | EpubError::Invalid(_) => ErrorCode::EpubParseFailed,
            EpubError::Io(_, ErrorKind::NotFound) => ErrorCode::EpubSourceMissing,
            EpubError::Io(..) => ErrorCode::EpubInvalidArchive,
        }
    }
}

impl From<zip::result::ZipError> for EpubError {
    fn from(e: zip::result::ZipError) -> Self {
        match e {
            zip::result::ZipError::Io(io) => EpubError::Io(io.to_string(), io.kind()),
            other => EpubError::NotAZip(other.to_string()),
        }
    }
}

impl From<std::io::Error> for EpubError {
    fn from(e: std::io::Error) -> Self {
        EpubError::Io(e.to_string(), e.kind())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_map_to_the_user_facing_set() {
        assert_eq!(
            EpubError::NotAZip("x".into()).code(),
            ErrorCode::EpubInvalidArchive
        );
        assert_eq!(
            EpubError::Unsafe(UnsafeReason::ParentTraversal("../a".into())).code(),
            ErrorCode::EpubUnsafePath
        );
        assert_eq!(
            EpubError::Unsafe(UnsafeReason::TotalTooLarge { size: 1 }).code(),
            ErrorCode::EpubTooLarge
        );
        assert_eq!(EpubError::MissingContainer.code(), ErrorCode::EpubNoPackage);
        assert_eq!(
            EpubError::Invalid("x".into()).code(),
            ErrorCode::EpubParseFailed
        );
        assert_eq!(
            EpubError::Io("x".into(), ErrorKind::NotFound).code(),
            ErrorCode::EpubSourceMissing
        );
        assert_eq!(
            EpubError::Io("x".into(), ErrorKind::PermissionDenied).code(),
            ErrorCode::EpubInvalidArchive
        );
    }

    #[test]
    fn messages_are_plain_sentences() {
        let m =
            EpubError::Unsafe(UnsafeReason::ParentTraversal("../../evil.txt".into())).to_string();
        assert!(
            m.starts_with("this EPUB was refused because it contains the path"),
            "{m}"
        );
    }
}
