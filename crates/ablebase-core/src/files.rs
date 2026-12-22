use std::fs::File;
use std::io::{self, Write};
use std::path::{Component, Path};

impl crate::Db {
    /// The native save dialog and explicit CLI paths can name the open database.
    pub fn check_export_path(&self, path: &Path) -> crate::Result<()> {
        let Some(source) = self.conn().path().filter(|name| !name.is_empty()) else {
            return Ok(());
        };
        let io_error = |e: io::Error| crate::Error::Internal(e.to_string());
        if !path.try_exists().map_err(io_error)? {
            return Ok(());
        }
        let dest = path.canonicalize().map_err(io_error)?;
        let library = Path::new(source).canonicalize().map_err(io_error)?;
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let mut protected = library.as_os_str().to_owned();
            protected.push(suffix);
            if dest == Path::new(&protected) {
                return Err(crate::Error::InvalidParams(
                    "export would overwrite the open library".into(),
                ));
            }
        }
        Ok(())
    }
}

/// Publish only a fully written, synced file. Keep staging on the destination volume.
pub fn publish(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    if path
        .components()
        .any(|part| matches!(part, Component::Normal(name) if name.to_string_lossy().contains(':')))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "alternate streams are unsupported",
        ));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let mut stage = tempfile::NamedTempFile::new_in(parent)?;
    write(stage.as_file_mut())?;
    stage.as_file().sync_all()?;
    stage.persist(path).map_err(|err| err.error)?;
    Ok(())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    publish(path, |file| file.write_all(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_open_library_and_journal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.db");
        let db = crate::Db::create(&path).unwrap();
        assert!(db.check_export_path(&path).is_err());
        db.conn()
            .execute("INSERT INTO meta VALUES ('test','value')", [])
            .unwrap();
        assert!(db
            .check_export_path(&dir.path().join("library.db-wal"))
            .is_err());
        assert!(crate::interchange::export_zip(&db, &path, true).is_err());
        assert_eq!(db.schema_version().unwrap(), "10");
    }

    #[test]
    fn alternate_stream_path_is_rejected_before_staging() {
        let dir = tempfile::tempdir().unwrap();
        assert!(write_atomic(&dir.path().join("resume:alternate.pdf"), b"data").is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn interrupted_publication_preserves_previous_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.zip");
        std::fs::write(&path, b"previous").unwrap();
        let result = publish(&path, |file| {
            file.write_all(b"partial")?;
            Err(io::Error::other("interrupted"))
        });
        assert!(result.is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"previous");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
