//! EPUB processing: safe archive access, package (OPF) parsing, navigation, the linearizer,
//! chapter detection and text preparation.
//!
//! Rule: depends only on `n2a-core`. EPUBs are untrusted input: entries are read in memory,
//! names are validated, sizes are limited, and nothing is fetched or rendered.

#![cfg_attr(test, allow(clippy::err_expect))]

pub mod archive;
pub mod container;
pub mod cover;
pub mod detector;
pub mod error;
pub mod extract;
pub mod linearize;
pub mod nav;
pub mod opf;
pub mod path;
pub mod patterns;
pub mod xml;

pub use archive::{EpubArchive, Limits};
pub use cover::{Cover, CoverSource, ImageKind, find_cover, sniff_image};
pub use detector::{DETECTOR_VERSION, Detection, Strategy, detect, render_detection};
pub use error::{EpubError, UnsafeReason};
pub use extract::{CLEANER_VERSION, PrepareOptions, clean_text, prepare_text};
pub use linearize::{
    Block, BlockKind, BookContent, LINEARIZER_VERSION, SpineDoc, fingerprint, linearize_html,
    render_blocks,
};
pub use nav::{Landmark, NavEntry, NavSource, NavWarning, Navigation};
pub use opf::{Creator, EpubVersion, GuideRef, ManifestItem, Metadata, Package, Series, SpineItem};

use std::io::{Read, Seek};

/// An opened EPUB: the archive plus its parsed package.
pub struct Epub<R: Read + Seek> {
    pub archive: EpubArchive<R>,
    pub package: Package,
}

impl<R: Read + Seek> Epub<R> {
    /// Open the archive, locate the package through `container.xml` and parse it.
    pub fn open(reader: R) -> Result<Self, EpubError> {
        let mut archive = EpubArchive::open(reader, Limits::default())?;
        let opf_path = container::find_package_path(&mut archive)?;
        let package = Package::parse(&mut archive, &opf_path)?;
        Ok(Self { archive, package })
    }

    /// The cover image, if one can be found.
    pub fn cover(&mut self) -> Option<Cover> {
        find_cover(&mut self.archive, &self.package)
    }
}

impl Epub<std::io::Cursor<Vec<u8>>> {
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, EpubError> {
        Self::open(std::io::Cursor::new(bytes))
    }
}

impl Epub<std::io::BufReader<std::fs::File>> {
    pub fn from_path(path: &std::path::Path) -> Result<Self, EpubError> {
        let f = std::fs::File::open(path).map_err(|e| EpubError::Io(e.to_string(), e.kind()))?;
        Self::open(std::io::BufReader::new(f))
    }
}
