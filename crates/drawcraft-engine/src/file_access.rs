//! Automation roots: confines file reads and writes when `--automation-read-root` or
//! `--automation-write-root` are configured.

use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roots {
    read: Vec<PathBuf>,
    write: Vec<PathBuf>,
}

impl Roots {
    pub fn new(read: &[String], write: &[String]) -> Result<Self, String> {
        let resolve = |flag: &str, dirs: &[String]| {
            dirs.iter()
                .map(|d| match std::fs::canonicalize(d) {
                    Ok(p) if p.is_dir() => Ok(p),
                    Ok(_) => Err(format!("{flag} {d}: not a folder")),
                    Err(e) => Err(format!("{flag} {d}: {e}")),
                })
                .collect::<Result<Vec<_>, String>>()
        };
        Ok(Self {
            read: resolve("--automation-read-root", read)?,
            write: resolve("--automation-write-root", write)?,
        })
    }

    pub fn none() -> Self {
        Self {
            read: Vec::new(),
            write: Vec::new(),
        }
    }

    pub fn check(&self, path: &Path, access: Access) -> Result<PathBuf, String> {
        let asked = taken_as(path);
        let (roots, what): (Vec<&PathBuf>, &str) = match access {
            Access::Read => (self.read.iter().chain(self.write.iter()).collect(), "read"),
            Access::Write => (self.write.iter().collect(), "written"),
        };
        match resolve(path) {
            Ok(resolved) if roots.iter().any(|r| resolved.starts_with(r)) => Ok(resolved),
            Ok(_) => Err(outside(&asked, &roots, what)),
            Err(why) if inside_as_far_as_it_exists(path, &roots) => {
                Err(format!("automation path rejected: {asked}: {why}"))
            }
            Err(_) => Err(outside(&asked, &roots, what)),
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        let list = |v: &[PathBuf]| {
            v.iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
        };
        let mut read_all: Vec<PathBuf> = self.read.clone();
        for w in &self.write {
            if !read_all.contains(w) {
                read_all.push(w.clone());
            }
        }
        serde_json::json!({
            "read": list(&read_all),
            "write": list(&self.write),
        })
    }

    pub fn folders(&self) -> (Option<&Path>, Option<&Path>) {
        let write = self.write.first().map(PathBuf::as_path);
        (self.read.first().map(PathBuf::as_path).or(write), write)
    }
}

pub fn folders_answer(roots: Option<&Roots>) -> serde_json::Value {
    match roots {
        Some(r) => {
            let (read, write) = r.folders();
            serde_json::json!({
                "read_folder": read.map(|p| p.display().to_string()),
                "write_folder": write.map(|p| p.display().to_string()),
                "confined": true,
            })
        }
        None => serde_json::json!({
            "read_folder": serde_json::Value::Null,
            "write_folder": serde_json::Value::Null,
            "confined": false,
        }),
    }
}

fn taken_as(path: &Path) -> String {
    match std::path::absolute(path) {
        Ok(abs) if path.is_relative() => format!("{} (taken as {})", path.display(), abs.display()),
        _ => path.display().to_string(),
    }
}

fn outside(asked: &str, roots: &[&PathBuf], what: &str) -> String {
    if roots.is_empty() {
        format!("automation path rejected: {asked} (no folders may be {what})")
    } else {
        let joined: Vec<String> = roots.iter().map(|r| r.display().to_string()).collect();
        format!(
            "automation path rejected: {asked} is outside the folders that may be {what}: {}",
            joined.join(", ")
        )
    }
}

fn inside_as_far_as_it_exists(path: &Path, roots: &[&PathBuf]) -> bool {
    let Ok(abs) = std::path::absolute(path) else {
        return false;
    };
    let mut cur = abs.as_path();
    loop {
        if let Ok(canon) = std::fs::canonicalize(cur) {
            return roots.iter().any(|r| canon.starts_with(r));
        }
        match cur.parent() {
            Some(p) => cur = p,
            None => return false,
        }
    }
}

fn resolve(path: &Path) -> Result<PathBuf, String> {
    if path.exists() {
        return std::fs::canonicalize(path).map_err(|e| e.to_string());
    }
    let mut existing = if path.is_absolute() {
        PathBuf::new()
    } else {
        std::env::current_dir().map_err(|e| e.to_string())?
    };
    let mut tail = Vec::new();
    let mut missing_seen = false;
    for comp in path.components() {
        match comp {
            Component::Prefix(prefix) => existing.push(prefix.as_os_str()),
            Component::RootDir => existing.push(comp.as_os_str()),
            Component::CurDir => {
                if missing_seen {
                    return Err("invalid path component".into());
                }
            }
            Component::ParentDir => {
                if missing_seen || !existing.is_dir() {
                    return Err("invalid path component".into());
                }
                existing.push("..");
            }
            Component::Normal(name) => {
                if missing_seen {
                    tail.push(name.to_os_string());
                } else {
                    existing.push(name);
                    match std::fs::symlink_metadata(&existing) {
                        Ok(meta) if meta.file_type().is_symlink() => {
                            if std::fs::canonicalize(&existing).is_err() {
                                return Err("refusing symlink to non-existent target".into());
                            }
                        }
                        Ok(_) => {}
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                            existing.pop();
                            missing_seen = true;
                            tail.push(name.to_os_string());
                        }
                        Err(e) => return Err(e.to_string()),
                    }
                }
            }
        }
    }
    let mut resolved = std::fs::canonicalize(&existing).map_err(|e| e.to_string())?;
    for seg in tail {
        resolved.push(seg);
    }
    Ok(resolved)
}

thread_local! {
    static CURRENT_ROOTS: RefCell<Option<Arc<Roots>>> = const { RefCell::new(None) };
}

pub fn current() -> Option<Arc<Roots>> {
    CURRENT_ROOTS.with(|c| c.borrow().clone())
}

pub fn confined<R>(roots: Option<&Arc<Roots>>, f: impl FnOnce() -> R) -> R {
    struct Reset(Option<Arc<Roots>>);
    impl Drop for Reset {
        fn drop(&mut self) {
            CURRENT_ROOTS.with(|c| *c.borrow_mut() = self.0.take());
        }
    }
    let prev = CURRENT_ROOTS.with(|c| {
        let old = c.borrow().clone();
        *c.borrow_mut() = roots.cloned();
        old
    });
    let _reset = Reset(prev);
    f()
}

pub fn check_read(path: impl AsRef<Path>) -> Result<PathBuf, String> {
    let p = path.as_ref();
    match current() {
        Some(r) => r.check(p, Access::Read),
        None => Ok(p.to_path_buf()),
    }
}

pub fn check_write(path: impl AsRef<Path>) -> Result<PathBuf, String> {
    let p = path.as_ref();
    match current() {
        Some(r) => r.check(p, Access::Write),
        None => Ok(p.to_path_buf()),
    }
}

pub fn read(path: impl AsRef<Path>) -> Result<Vec<u8>, String> {
    let p = check_read(path)?;
    std::fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))
}

pub fn read_to_string(path: impl AsRef<Path>) -> Result<String, String> {
    let p = check_read(path)?;
    std::fs::read_to_string(&p).map_err(|e| format!("read {}: {e}", p.display()))
}

pub fn write(path: impl AsRef<Path>, bytes: &[u8]) -> Result<(), String> {
    let p = check_write(path)?;
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
    }
    std::fs::write(&p, bytes).map_err(|e| format!("write {}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "drawcraft_file_access_{label}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    #[test]
    fn dangling_symlink_inside_write_root_cannot_escape() {
        let base = unique_temp_dir("symlink_escape");
        let write_root = base.join("allowed_write");
        let outside_dir = base.join("outside");
        std::fs::create_dir_all(&write_root).unwrap();
        std::fs::create_dir_all(&outside_dir).unwrap();

        let outside_target = outside_dir.join("pwned.txt");
        let dangling_link = write_root.join("escape.txt");
        std::os::unix::fs::symlink(&outside_target, &dangling_link).unwrap();

        let roots =
            Arc::new(Roots::new(&[], &[write_root.to_string_lossy().into_owned()]).unwrap());
        let res = confined(Some(&roots), || write(&dangling_link, b"owned"));
        assert!(
            res.is_err(),
            "dangling symlink write must be rejected: {res:?}"
        );
        assert!(
            !outside_target.exists(),
            "outside target must never be created via dangling symlink"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn confined_restores_previous_roots_and_blocks_parent_after_missing() {
        let base = unique_temp_dir("confined_reset");
        let read_root = base.join("read_dir");
        let write_root = base.join("write_dir");
        std::fs::create_dir_all(&read_root).unwrap();
        std::fs::create_dir_all(&write_root).unwrap();

        let allowed_file = read_root.join("hello.txt");
        std::fs::write(&allowed_file, b"hello").unwrap();

        let roots = Arc::new(
            Roots::new(
                &[read_root.to_string_lossy().into_owned()],
                &[write_root.to_string_lossy().into_owned()],
            )
            .unwrap(),
        );

        assert!(current().is_none());
        let nested_out = confined(Some(&roots), || {
            assert!(current().is_some());
            assert_eq!(read_to_string(&allowed_file).unwrap(), "hello");
            let traversal = write_root.join("missing/../escape.txt");
            assert!(check_write(&traversal).is_err());

            let json = roots.to_json();
            assert_eq!(json["read"].as_array().unwrap().len(), 2);
            assert_eq!(json["write"].as_array().unwrap().len(), 1);
            let answer_some = folders_answer(Some(&roots));
            assert_eq!(answer_some["confined"], true);
            assert!(answer_some["read_folder"].is_string());
            assert!(answer_some["write_folder"].is_string());

            let inner = Arc::new(Roots::none());
            confined(Some(&inner), || {
                assert!(read_to_string(&allowed_file).is_err());
            });
            assert_eq!(current().as_deref(), Some(roots.as_ref()));
            read_to_string(&allowed_file).unwrap()
        });
        assert_eq!(nested_out, "hello");
        assert!(
            current().is_none(),
            "CURRENT_ROOTS must reset after confined()"
        );

        let answer_none = folders_answer(None);
        assert_eq!(answer_none["confined"], false);
        assert!(answer_none["read_folder"].is_null());
        assert!(answer_none["write_folder"].is_null());

        let _ = std::fs::remove_dir_all(&base);
    }
}
