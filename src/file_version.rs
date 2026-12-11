//! One version of a file on disk, and images that belong to it.

use cosmic::widget::image::Handle;
use std::fs::Metadata;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::item::ItemMetadata;

/// Changes when the content of a file changes, also if a new file replaces it.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct FileVersion {
    modified: Option<SystemTime>,
    size: Option<u64>,
    inode: Option<u64>,
}

impl FileVersion {
    pub fn new(metadata: &Metadata) -> Self {
        #[cfg(unix)]
        let inode = Some(std::os::unix::fs::MetadataExt::ino(metadata));
        #[cfg(not(unix))]
        let inode = None;

        Self {
            modified: metadata.modified().ok(),
            size: Some(metadata.len()),
            inode,
        }
    }

    /// Uses the metadata that the item already has. Does not read the disk.
    pub fn from_item(metadata: &ItemMetadata) -> Self {
        match metadata {
            ItemMetadata::Path { metadata, .. } => Self::new(metadata),
            _ => Self {
                modified: metadata.modified(),
                size: metadata.file_size(),
                inode: None,
            },
        }
    }
}

/// Make an image handle for one version of a file.
///
/// The renderer keeps images by the id of the handle. [`Handle::from_path`] makes the id from the
/// path only, so the renderer continues to draw the old image after the file changes. This handle
/// loads the same path, but its id also has the version of the file.
pub fn image_handle(path: impl Into<PathBuf>, version: FileVersion) -> Handle {
    let path = path.into();
    let mut hasher = rustc_hash::FxHasher::default();
    version.hash(&mut hasher);
    let id = Handle::from_path(path.join(format!("{:016x}", hasher.finish()))).id();
    Handle::Path(id, path)
}

/// Like [`image_handle`], with the version that is on disk now.
pub fn image_handle_from_disk(path: &Path) -> Handle {
    match std::fs::metadata(path) {
        Ok(metadata) => image_handle(path, FileVersion::new(&metadata)),
        Err(_) => Handle::from_path(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use std::time::Duration;

    fn set_modified(path: &Path, seconds: u64) {
        File::options()
            .write(true)
            .open(path)
            .and_then(|file| {
                file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
            })
            .expect("set file time");
    }

    #[test]
    fn handle_is_the_same_until_the_file_changes() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("image.png");
        fs::write(&path, "one").expect("write");
        set_modified(&path, 1000);
        let first = image_handle_from_disk(&path);
        assert_eq!(first.id(), image_handle_from_disk(&path).id());

        // Written in place, with the same size
        fs::write(&path, "two").expect("write");
        set_modified(&path, 1001);
        let second = image_handle_from_disk(&path);
        assert_ne!(first.id(), second.id());

        // Replaced by a different file with the same size and time
        let other = dir.path().join("other.png");
        fs::write(&other, "six").expect("write");
        set_modified(&other, 1001);
        fs::rename(&other, &path).expect("rename");
        assert_ne!(second.id(), image_handle_from_disk(&path).id());
    }

    #[test]
    fn handle_loads_the_real_path() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("image.png");
        let missing = image_handle_from_disk(&path);
        assert_eq!(missing.id(), Handle::from_path(&path).id());

        fs::write(&path, "one").expect("write");
        for handle in [missing, image_handle_from_disk(&path)] {
            assert!(matches!(handle, Handle::Path(_, handle_path) if handle_path == path));
        }
    }
}
