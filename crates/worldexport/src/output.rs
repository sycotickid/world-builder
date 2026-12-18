//! Output targets for [`crate::run_export_to`]: a directory on disk (desktop) or an
//! in-memory file set (web/WASM, where there is no file system).
//!
//! Files are addressed by relative names using `/` separators.

use std::fs::File;
use std::io::{self, BufWriter, Cursor, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::Result;

type Files = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

/// Where exported files go.
#[derive(Clone, Debug)]
pub enum Output {
    /// Root directory on disk.
    Disk(PathBuf),
    /// In-memory files, collected in creation order (a re-written name replaces the old bytes).
    Memory(Files),
}

impl Output {
    pub fn disk(dir: impl Into<PathBuf>) -> Self {
        Output::Disk(dir.into())
    }

    pub fn memory() -> Self {
        Output::Memory(Arc::default())
    }

    /// Path of a relative file name (for disk output; memory output returns the name).
    pub fn path(&self, rel: &str) -> PathBuf {
        match self {
            Output::Disk(dir) => rel.split('/').fold(dir.clone(), |p, part| p.join(part)),
            Output::Memory(_) => PathBuf::from(rel),
        }
    }

    /// Opens a file for writing (parent directories are created on disk).
    pub fn create(&self, rel: &str) -> Result<OutFile> {
        match self {
            Output::Disk(_) => {
                let path = self.path(rel);
                Ok(OutFile::Disk(create_disk(&path)?))
            }
            Output::Memory(files) => Ok(OutFile::Memory(MemFile {
                name: rel.to_string(),
                buf: Cursor::new(Vec::new()),
                files: files.clone(),
            })),
        }
    }

    /// Writes a whole file at once.
    pub fn write(&self, rel: &str, bytes: &[u8]) -> Result<()> {
        match self {
            Output::Disk(_) => {
                let path = self.path(rel);
                if let Some(d) = path.parent() {
                    std::fs::create_dir_all(d)?;
                }
                std::fs::write(path, bytes)?;
            }
            Output::Memory(files) => store(files, rel.to_string(), bytes.to_vec()),
        }
        Ok(())
    }

    /// Takes the collected in-memory files (empty for disk output).
    pub fn take_files(&self) -> Vec<(String, Vec<u8>)> {
        match self {
            Output::Disk(_) => Vec::new(),
            Output::Memory(files) => std::mem::take(&mut *files.lock().expect("lock")),
        }
    }
}

fn create_disk(path: &Path) -> Result<BufWriter<File>> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    Ok(BufWriter::with_capacity(1 << 20, File::create(path)?))
}

fn store(files: &Files, name: String, bytes: Vec<u8>) {
    let mut f = files.lock().expect("lock");
    match f.iter_mut().find(|(n, _)| *n == name) {
        Some(slot) => slot.1 = bytes,
        None => f.push((name, bytes)),
    }
}

/// An in-memory file; its bytes are stored in the owning [`Output`] when dropped.
pub struct MemFile {
    name: String,
    buf: Cursor<Vec<u8>>,
    files: Files,
}

impl Drop for MemFile {
    fn drop(&mut self) {
        let bytes = std::mem::take(self.buf.get_mut());
        store(&self.files, std::mem::take(&mut self.name), bytes);
    }
}

/// A writable, seekable output file.
pub enum OutFile {
    Disk(BufWriter<File>),
    Memory(MemFile),
}

impl Write for OutFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            OutFile::Disk(w) => w.write(buf),
            OutFile::Memory(m) => m.buf.write(buf),
        }
    }
    fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
        match self {
            OutFile::Disk(w) => w.write_all(buf),
            OutFile::Memory(m) => m.buf.write_all(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            OutFile::Disk(w) => w.flush(),
            OutFile::Memory(_) => Ok(()),
        }
    }
}

impl Seek for OutFile {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            OutFile::Disk(w) => w.seek(pos),
            OutFile::Memory(m) => m.buf.seek(pos),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_output_collects_files() {
        let out = Output::memory();
        {
            let mut f = out.create("a/b.txt").unwrap();
            f.write_all(b"hello").unwrap();
        }
        out.write("c.json", b"{}").unwrap();
        out.write("c.json", b"[]").unwrap();
        let files = out.take_files();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0], ("a/b.txt".to_string(), b"hello".to_vec()));
        assert_eq!(files[1].1, b"[]");
    }

    #[test]
    fn disk_paths_use_native_separators() {
        let out = Output::disk("root");
        assert_eq!(
            out.path("x/y/z.png"),
            Path::new("root").join("x").join("y").join("z.png")
        );
    }
}
