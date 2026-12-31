//! Local files: cases, change records with their backups, and the log.
//! Everything stays on this PC.

use crate::case::Case;
use crate::gate::Change;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Store {
    root: PathBuf,
    log: Mutex<()>,
}

impl Store {
    pub fn open(root: impl Into<PathBuf>) -> io::Result<Self> {
        let root = root.into();
        fs::create_dir_all(root.join("cases"))?;
        fs::create_dir_all(root.join("changes"))?;
        Ok(Self {
            root,
            log: Mutex::new(()),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Writes to a temporary file, flushes it to disk, then swaps it in, so a
    /// power cut never leaves half a record.
    fn save<T: Serialize>(&self, dir: &str, id: &str, v: &T) -> io::Result<()> {
        let path = self.path(dir, id)?;
        let tmp = path.with_extension("tmp");
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(v)?)?;
        f.sync_all()?;
        drop(f);
        fs::rename(tmp, path)
    }

    fn load<T: DeserializeOwned>(&self, dir: &str, id: &str) -> io::Result<T> {
        Ok(serde_json::from_slice(&fs::read(self.path(dir, id)?)?)?)
    }

    fn path(&self, dir: &str, id: &str) -> io::Result<PathBuf> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad id"));
        }
        Ok(self.root.join(dir).join(format!("{id}.json")))
    }

    fn list<T: DeserializeOwned>(&self, dir: &str) -> Vec<T> {
        fs::read_dir(self.root.join(dir))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| serde_json::from_slice(&fs::read(e.path()).ok()?).ok())
            .collect()
    }

    pub fn save_case(&self, c: &Case) -> io::Result<()> {
        self.save("cases", &c.id, c)
    }
    pub fn case(&self, id: &str) -> io::Result<Case> {
        self.load("cases", id)
    }
    /// Removes a conversation. Change records and their backups stay.
    pub fn delete_case(&self, id: &str) -> io::Result<()> {
        fs::remove_file(self.path("cases", id)?)
    }
    pub fn cases(&self) -> Vec<Case> {
        let mut v: Vec<Case> = self.list("cases");
        v.sort_by_key(|c| std::cmp::Reverse(c.created));
        v
    }
    pub fn save_change(&self, c: &Change) -> io::Result<()> {
        self.save("changes", &c.id, c)
    }
    pub fn change(&self, id: &str) -> io::Result<Change> {
        self.load("changes", id)
    }
    pub fn changes(&self) -> Vec<Change> {
        let mut v: Vec<Change> = self.list("changes");
        v.sort_by_key(|c| std::cmp::Reverse(c.time));
        v
    }

    pub fn log(&self, kind: &str, detail: Value) -> io::Result<()> {
        let _guard = self.log.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.join("log.jsonl"))?;
        writeln!(
            f,
            "{}",
            json!({"time": crate::now_ms(), "kind": kind, "detail": detail})
        )
    }
}
