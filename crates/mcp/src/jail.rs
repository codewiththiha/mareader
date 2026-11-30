//! Optional `--root` directory confinement for MCP file read and write paths.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Confines file read/write paths under a canonical root directory when set.
#[derive(Clone, Debug, Default)]
pub struct RootJail {
    root: Option<PathBuf>,
}

impl RootJail {
    /// Canonicalizes an optional `--root` directory.
    pub fn new(root: Option<PathBuf>) -> Result<Self, String> {
        let root = match root {
            None => None,
            Some(dir) => Some(
                std::fs::canonicalize(&dir)
                    .map_err(|e| format!("invalid --root {}: {e}", dir.display()))?,
            ),
        };
        Ok(Self { root })
    }

    /// Checks standard path-bearing command parameters against `--root`.
    pub fn check_command_paths(&self, id: &str, params: &Value) -> Result<(), String> {
        if self.root.is_none() {
            return Ok(());
        }
        let Some(obj) = params.as_object() else {
            return Ok(());
        };
        for key in ["path", "folder", "dir", "file", "root"] {
            if let Some(raw) = obj.get(key).and_then(Value::as_str) {
                self.check_read(Path::new(raw))
                    .map_err(|why| format!("{id}: {why}"))?;
            }
        }
        Ok(())
    }

    /// Confirms an existing readable path stays inside `--root`.
    pub fn check_read(&self, path: &Path) -> Result<PathBuf, String> {
        let Some(root) = self.root.as_deref() else {
            return Ok(path.to_path_buf());
        };
        let resolved = std::fs::canonicalize(path)
            .map_err(|e| format!("cannot resolve path {}: {e}", path.display()))?;
        if !resolved.starts_with(root) {
            return Err(format!(
                "path {} escapes --root {}",
                resolved.display(),
                root.display()
            ));
        }
        Ok(resolved)
    }

    /// Confirms an output path's parent directory stays inside `--root`.
    pub fn check_write(&self, path: &Path) -> Result<PathBuf, String> {
        let Some(root) = self.root.as_deref() else {
            return Ok(path.to_path_buf());
        };
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let canon_parent = std::fs::canonicalize(parent)
            .map_err(|e| format!("cannot resolve parent {}: {e}", parent.display()))?;
        if !canon_parent.starts_with(root) {
            return Err(format!(
                "output path {} escapes --root {}",
                path.display(),
                root.display()
            ));
        }
        let name = path
            .file_name()
            .ok_or_else(|| format!("output path {} has no file name", path.display()))?;
        let target = canon_parent.join(name);
        match std::fs::canonicalize(&target) {
            Ok(resolved) if resolved.starts_with(root) => Ok(resolved),
            Ok(resolved) => Err(format!(
                "output path {} escapes --root through {}",
                path.display(),
                resolved.display()
            )),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if std::fs::symlink_metadata(&target)
                    .is_ok_and(|meta| meta.file_type().is_symlink())
                {
                    return Err(format!(
                        "output path {} is a dangling symlink",
                        path.display()
                    ));
                }
                Ok(target)
            }
            Err(e) => Err(format!("cannot resolve output {}: {e}", path.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RootJail;

    #[cfg(unix)]
    #[test]
    fn write_path_rejects_symlink_escape() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path().join("root");
        std::fs::create_dir(&root).expect("root");
        let outside = temp.path().join("outside.txt");
        std::fs::write(&outside, "outside").expect("outside file");
        symlink(&outside, root.join("link.txt")).expect("symlink");

        let jail = RootJail::new(Some(root.clone())).expect("jail");
        assert!(jail.check_write(&root.join("link.txt")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn write_path_rejects_dangling_symlink() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path().join("root");
        std::fs::create_dir(&root).expect("root");
        symlink(temp.path().join("missing"), root.join("dangling.txt")).expect("symlink");

        let jail = RootJail::new(Some(root.clone())).expect("jail");
        assert!(jail.check_write(&root.join("dangling.txt")).is_err());
    }

    #[test]
    fn write_path_allows_new_file_in_root() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path().join("root");
        std::fs::create_dir(&root).expect("root");
        let path = root.join("new.png");

        let jail = RootJail::new(Some(root.clone())).expect("jail");
        let expected = std::fs::canonicalize(&root)
            .expect("canonical root")
            .join("new.png");
        assert_eq!(jail.check_write(&path).expect("allowed"), expected);
    }
}
