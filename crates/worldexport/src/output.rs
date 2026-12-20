//! Output targets for [`crate::run_export_to`]: a directory on disk (desktop) or an
//! in-memory file set (web/WASM, where there is no file system).
//!
//! Files are addressed by relative names using `/` separators.
//!
//! Disk files are written atomically (HOST-10): bytes go to `{name}.part`, which is synced
//! and renamed over the target only when the writer finished cleanly — its last operation
//! was a successful `flush` (every exporter flushes when done). A failed, cancelled or
//! panicking export removes the partial file instead of leaving one that looks valid.

use std::fs::File;
use std::io::{self, BufWriter, Cursor, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::Result;

type Files = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

thread_local! {
    /// Cancel flag of the export running on this thread (see [`with_cancel`]).
    static CANCEL: std::cell::RefCell<Option<Arc<std::sync::atomic::AtomicBool>>> =
        const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// First disk file on this thread that finished cleanly but could not be moved into
    /// place (see [`take_commit_error`]).
    static COMMIT_ERROR: std::cell::RefCell<Option<io::Error>> =
        const { std::cell::RefCell::new(None) };
}

/// Takes the error of the first disk file on this thread whose final sync or rename
/// failed since the last call. A [`DiskFile`] commits when it is dropped, where the error
/// cannot be returned, so exporters check this after their writers are gone.
pub fn take_commit_error() -> Option<io::Error> {
    COMMIT_ERROR.with(|e| e.borrow_mut().take())
}

fn record_commit_error(error: io::Error) {
    COMMIT_ERROR.with(|e| {
        e.borrow_mut().get_or_insert(error);
    });
}

/// Message of the I/O error returned by writes after cancellation.
pub const CANCELLED: &str = "export cancelled";

/// Runs `f` (an export) so that once `flag` is set, every write to an [`OutFile`] or
/// [`Output::write`] on this thread fails with [`CANCELLED`] (HOST-09). Exports write as
/// they go (raster rows in chunks), so a cancel takes effect within one chunk, and the
/// partial file is removed (atomic disk files).
pub fn with_cancel<T>(flag: &Arc<std::sync::atomic::AtomicBool>, f: impl FnOnce() -> T) -> T {
    let prev = CANCEL.with(|c| c.borrow_mut().replace(flag.clone()));
    struct Restore(Option<Arc<std::sync::atomic::AtomicBool>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let prev = self.0.take();
            CANCEL.with(|c| *c.borrow_mut() = prev);
        }
    }
    let _restore = Restore(prev);
    f()
}

/// Fails once the current thread's export was cancelled.
pub fn check_cancel() -> io::Result<()> {
    let cancelled = CANCEL.with(|c| {
        c.borrow()
            .as_ref()
            .is_some_and(|f| f.load(std::sync::atomic::Ordering::Relaxed))
    });
    if cancelled {
        Err(io::Error::new(io::ErrorKind::Interrupted, CANCELLED))
    } else {
        Ok(())
    }
}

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
        check_cancel()?;
        match self {
            Output::Disk(_) => {
                let path = self.path(rel);
                write_atomic(&path, bytes)?;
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

/// Temporary sibling of `path` used while it is written.
fn part_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".part");
    path.with_file_name(name)
}

/// Writes `bytes` to `path` atomically: temp file, `fsync`, rename (HOST-10). On error
/// the temp file is removed and `path` is left untouched.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(d) = path.parent()
        && !d.as_os_str().is_empty()
    {
        std::fs::create_dir_all(d)?;
    }
    let tmp = part_path(path);
    let r = (|| {
        {
            let mut f = File::create(&tmp)?;
            f.write_all(bytes)?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, path)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

fn create_disk(path: &Path) -> Result<DiskFile> {
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = part_path(path);
    let w = BufWriter::with_capacity(1 << 20, File::create(&tmp)?);
    Ok(DiskFile {
        w: Some(w),
        tmp,
        path: path.to_path_buf(),
        clean: false,
    })
}

/// A disk file being written to its `.part` sibling (see the module docs).
pub struct DiskFile {
    w: Option<BufWriter<File>>,
    tmp: PathBuf,
    path: PathBuf,
    /// The last operation was a successful flush (nothing written or failed since).
    clean: bool,
}

impl DiskFile {
    fn w(&mut self) -> &mut BufWriter<File> {
        self.w.as_mut().expect("open until dropped")
    }
    fn track<T>(&mut self, r: io::Result<T>) -> io::Result<T> {
        self.clean = false;
        r
    }
}

impl Drop for DiskFile {
    fn drop(&mut self) {
        let Some(w) = self.w.take() else { return };
        let commit = self.clean && !std::thread::panicking();
        if !commit {
            let _ = std::fs::remove_file(&self.tmp);
            return;
        }
        let moved = w
            .into_inner()
            .map_err(|e| e.into_error())
            .and_then(|f| f.sync_all())
            .and_then(|()| std::fs::rename(&self.tmp, &self.path));
        if let Err(e) = moved {
            let _ = std::fs::remove_file(&self.tmp);
            record_commit_error(io::Error::new(
                e.kind(),
                format!("cannot move {} into place: {e}", self.path.display()),
            ));
        }
    }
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
    Disk(DiskFile),
    Memory(MemFile),
}

impl Write for OutFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        check_cancel()?;
        match self {
            OutFile::Disk(d) => {
                let r = d.w().write(buf);
                d.track(r)
            }
            OutFile::Memory(m) => m.buf.write(buf),
        }
    }
    fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
        check_cancel()?;
        match self {
            OutFile::Disk(d) => {
                let r = d.w().write_all(buf);
                d.track(r)
            }
            OutFile::Memory(m) => m.buf.write_all(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        if let Err(e) = check_cancel() {
            if let OutFile::Disk(d) = self {
                d.clean = false;
            }
            return Err(e);
        }
        match self {
            OutFile::Disk(d) => {
                let r = d.w().flush();
                d.clean = r.is_ok();
                r
            }
            OutFile::Memory(_) => Ok(()),
        }
    }
}

impl Seek for OutFile {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            OutFile::Disk(d) => {
                let r = d.w().seek(pos);
                d.track(r)
            }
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

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("terracana-out-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// Disk files appear only once written completely; failed writes leave no file (and
    /// do not replace an existing one).
    #[test]
    fn disk_files_are_atomic() {
        let dir = temp_dir("atomic");
        let out = Output::disk(&dir);
        {
            let mut f = out.create("ok.txt").unwrap();
            f.write_all(b"hello").unwrap();
            assert!(
                !dir.join("ok.txt").exists(),
                "visible before it was finished"
            );
            f.flush().unwrap();
        }
        assert_eq!(std::fs::read(dir.join("ok.txt")).unwrap(), b"hello");
        {
            // Abandoned mid-write (error path): the old file survives, no .part remains.
            let mut f = out.create("ok.txt").unwrap();
            f.write_all(b"partial").unwrap();
        }
        assert_eq!(std::fs::read(dir.join("ok.txt")).unwrap(), b"hello");
        out.write("whole.json", b"{}").unwrap();
        assert_eq!(std::fs::read(dir.join("whole.json")).unwrap(), b"{}");
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_commits_are_reported() {
        let dir = temp_dir("commit");
        let out = Output::disk(&dir);
        std::fs::create_dir_all(dir.join("taken.txt").join("inside")).unwrap();
        let _ = take_commit_error();
        {
            let mut f = out.create("taken.txt").unwrap();
            f.write_all(b"hello").unwrap();
            f.flush().unwrap();
        }
        let error = take_commit_error().expect("the failed rename was swallowed");
        assert!(error.to_string().contains("taken.txt"), "{error}");
        assert!(take_commit_error().is_none());
        assert!(!dir.join("taken.txt.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancelled_exports_stop_writing() {
        let dir = temp_dir("cancel");
        let out = Output::disk(&dir);
        let flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let r = with_cancel(&flag, || -> io::Result<()> {
            let mut f = out
                .create("big.bin")
                .map_err(|e| io::Error::other(e.to_string()))?;
            f.write_all(b"chunk 1")?;
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
            f.write_all(b"chunk 2")?;
            f.flush()
        });
        assert_eq!(r.unwrap_err().to_string(), CANCELLED);
        assert!(!dir.join("big.bin").exists());
        // Outside the scope writes work again.
        out.write("after.txt", b"x").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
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
