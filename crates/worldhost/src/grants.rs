//! Paths the user chose in a native dialog (HOST-35). The desktop host opens the save,
//! open and folder dialogs itself and records each choice here; commands that write or
//! read a path the webview passes back (exports, opening a project) accept only recorded
//! paths, so a compromised or buggy page cannot make the host touch arbitrary files.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::api::R;
use crate::sync::MutexExt;

/// Remembered choices; the oldest are forgotten beyond this.
const MAX_GRANTS: usize = 256;

#[derive(Default)]
pub struct PathGrants {
    granted: Mutex<(HashSet<PathBuf>, Vec<PathBuf>)>,
}

impl PathGrants {
    /// Records a path the user picked and returns it as the string handed to the page.
    pub fn grant(&self, path: PathBuf) -> String {
        let text = path.display().to_string();
        let mut g = self.granted.lck();
        if g.0.insert(path.clone()) {
            g.1.push(path);
            if g.1.len() > MAX_GRANTS {
                let oldest = g.1.remove(0);
                g.0.remove(&oldest);
            }
        }
        text
    }

    pub fn is_granted(&self, path: &Path) -> bool {
        self.granted.lck().0.contains(path)
    }

    /// Accepts only a path recorded by [`Self::grant`].
    pub fn check(&self, path: &str) -> R<PathBuf> {
        let p = PathBuf::from(path);
        if self.is_granted(&p) {
            Ok(p)
        } else {
            Err(format!(
                "{path} was not chosen in a file dialog; choose the location again"
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_picked_paths_pass() {
        let g = PathGrants::default();
        let picked = g.grant(PathBuf::from("/home/u/maps/world.png"));
        assert_eq!(
            g.check(&picked).unwrap(),
            PathBuf::from("/home/u/maps/world.png")
        );
        assert!(g.check("/home/u/.bashrc").is_err());
        assert!(g.check("/home/u/maps/world.png/../../.bashrc").is_err());
        for index in 0..MAX_GRANTS {
            g.grant(PathBuf::from(format!("/tmp/{index}")));
        }
        assert!(g.check(&picked).is_err(), "the oldest grant is forgotten");
        assert!(g.check(&format!("/tmp/{}", MAX_GRANTS - 1)).is_ok());
    }
}
