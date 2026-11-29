use std::io::Write;

use super::super::WriteError;
use super::super::index::{ENTRY_TYPE_HARDLINK, ENTRY_TYPE_SYMLINK, EntryRecord};
use super::super::metadata::Metadata;
use super::{Writer, validate_link, validate_metadata, validate_path};

struct Link<'a> {
    entry_type: u8,
    path: &'a str,
    target: &'a str,
}

impl<W: Write> Writer<W> {
    /// Adds a symbolic link. The target is stored verbatim.
    pub fn add_symlink(
        &mut self,
        path: &str,
        target: &str,
        metadata: Metadata,
    ) -> Result<(), WriteError> {
        self.add_link(
            Link {
                entry_type: ENTRY_TYPE_SYMLINK,
                path,
                target,
            },
            metadata,
        )
    }

    /// Adds a hard link. The target is stored verbatim and is not checked
    /// against existing entries.
    pub fn add_hardlink(
        &mut self,
        path: &str,
        target: &str,
        metadata: Metadata,
    ) -> Result<(), WriteError> {
        self.add_link(
            Link {
                entry_type: ENTRY_TYPE_HARDLINK,
                path,
                target,
            },
            metadata,
        )
    }

    fn add_link(&mut self, link: Link<'_>, metadata: Metadata) -> Result<(), WriteError> {
        validate_path(link.path)?;
        validate_link(link.target)?;
        validate_metadata(metadata)?;
        self.index.add(EntryRecord {
            entry_type: link.entry_type,
            metadata,
            path: link.path,
            size: 0,
            link_target: Some(link.target),
            extents: &[],
        })?;
        Ok(())
    }
}
