use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

pub const POLL: Duration = Duration::from_millis(200);

/// Windows often holds a file that was just written for a moment (virus scanner, indexer): opening, renaming or
/// deleting it then fails with "used by another process" (os error 32) or "access denied" (5). That is never a real
/// failure here, so every file step of the link waits and tries again, up to about 3 seconds, before giving up.
pub fn busy(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5) | Some(32) | Some(33)) || e.kind() == std::io::ErrorKind::PermissionDenied
}

pub fn retry<T>(mut step: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut wait = 15;
    for _ in 0..14 {
        match step() {
            Err(e) if busy(&e) => {
                std::thread::sleep(Duration::from_millis(wait));
                wait = (wait * 2).min(400);
            }
            other => return other,
        }
    }
    step()
}

/// Leftovers of earlier runs: request files that never got sent, old answers and pictures (they were never cleaned
/// up and grew to hundreds of MB). Only Cubify's own link files, only ones older than the given age.
fn clean(dir: &Path, older_than: Duration, only_ext: Option<&str>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.filter_map(|e| e.ok()) {
        let p = e.path();
        if !p.is_file() || only_ext.is_some_and(|x| !p.extension().is_some_and(|y| y.eq_ignore_ascii_case(x))) {
            continue;
        }
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > older_than);
        if old {
            let _ = std::fs::remove_file(&p);
        }
    }
}

pub struct Link {
    pub dir: PathBuf,
    inbox: PathBuf,
    outbox: PathBuf,
    done: PathBuf,
    last_poll: Option<Instant>,
    sizes: HashMap<PathBuf, (u64, Instant)>,
    /// Requests already run: one whose file couldn't be moved out of the inbox is never run a second time.
    seen: HashSet<String>,
}

pub struct Command {
    pub id: String,
    pub body: Value,
}

pub fn requested() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--link" {
            return Some(args.next().filter(|n| !n.starts_with("--")).map(PathBuf::from).unwrap_or_else(default_dir));
        }
        if let Some(p) = a.strip_prefix("--link=") {
            return Some(PathBuf::from(p));
        }
    }
    std::env::var_os("CUBIFY_LINK").filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub fn folder() -> PathBuf {
    requested().unwrap_or_else(default_dir)
}

pub fn default_dir() -> PathBuf {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = env("USERPROFILE").or_else(|| env("HOME")).unwrap_or_default();
    if cfg!(target_os = "windows") {
        env("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming")).join("Cubify").join("link")
    } else if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support").join("Cubify").join("link")
    } else {
        env("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local").join("share")).join("cubify").join("link")
    }
}

impl Link {
    pub fn open(dir: PathBuf) -> std::io::Result<Self> {
        let inbox = dir.join("in");
        let outbox = dir.join("out");
        let done = inbox.join("done");
        for d in [&inbox, &outbox, &done] {
            std::fs::create_dir_all(d)?;
        }
        clean(&inbox, Duration::from_secs(60), Some("tmp"));
        clean(&done, Duration::from_secs(24 * 3600), None);
        clean(&outbox, Duration::from_secs(3600), None);
        Ok(Self { dir, inbox, outbox, done, last_poll: None, sizes: HashMap::new(), seen: HashSet::new() })
    }

    pub fn poll(&mut self) -> Option<Command> {
        let now = Instant::now();
        if self.last_poll.is_some_and(|t| now.duration_since(t) < POLL) {
            return None;
        }
        self.last_poll = Some(now);
        let mut files: Vec<PathBuf> = std::fs::read_dir(&self.inbox)
            .ok()?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")))
            .collect();
        files.sort();
        self.sizes.retain(|p, _| files.contains(p));
        for path in files {
            let Ok(len) = std::fs::metadata(&path).map(|m| m.len()) else { continue };
            let entry = self.sizes.entry(path.clone()).or_insert((len, now));
            if entry.0 != len {
                *entry = (len, now);
                continue;
            }
            if now.duration_since(entry.1) < POLL || len == 0 {
                continue;
            }
            self.sizes.remove(&path);
            let id = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if self.seen.contains(&id) {
                let _ = retry(|| std::fs::remove_file(&path));
                continue;
            }
            let Ok(text) = retry(|| std::fs::read_to_string(&path)) else { continue };
            self.seen.insert(id.clone());
            if retry(|| std::fs::rename(&path, self.done.join(path.file_name().unwrap_or_default()))).is_err() {
                let _ = retry(|| std::fs::remove_file(&path));
            }
            let body = match serde_json::from_str::<Value>(&text) {
                Ok(v) => v,
                Err(e) => json!({ "cmd": "__bad_json", "error": format!("{e}") }),
            };
            return Some(Command { id, body });
        }
        None
    }

    pub fn image_path(&self, id: &str, k: usize) -> PathBuf {
        self.outbox.join(format!("{id}_{k}.png"))
    }

    pub fn answer(&self, id: &str, answer: &Value) {
        let path = self.outbox.join(format!("{id}.json"));
        let tmp = self.outbox.join(format!("{id}.json.tmp"));
        let text = serde_json::to_string_pretty(answer).unwrap_or_else(|_| "{}".into());
        if retry(|| std::fs::write(&tmp, &text)).is_ok() {
            let _ = std::fs::remove_file(&path);
            let _ = retry(|| std::fs::rename(&tmp, &path));
        }
    }
}

pub fn write_image(img: &crate::image::Image, path: &Path) -> Result<(), String> {
    let tmp = path.with_extension("png.tmp");
    img.write_png(&tmp)?;
    let _ = std::fs::remove_file(path);
    retry(|| std::fs::rename(&tmp, path)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_waits_until_its_file_stops_growing() {
        let dir = std::env::temp_dir().join(format!("cubify_link_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut link = Link::open(dir.clone()).unwrap();
        std::fs::write(dir.join("in/0001.json"), r#"{"cmd":"log"}"#).unwrap();
        assert!(link.poll().is_none());
        assert!(link.poll().is_none());
        std::thread::sleep(POLL + Duration::from_millis(30));
        let c = link.poll().expect("command");
        assert_eq!(c.id, "0001");
        assert_eq!(c.body["cmd"], "log");
        assert!(dir.join("in/done/0001.json").exists());
        link.answer("0001", &json!({ "ok": true }));
        let a: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("out/0001.json")).unwrap()).unwrap();
        assert_eq!(a["ok"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_busy_file_step_is_tried_again() {
        let mut n = 0;
        let r = retry(|| {
            n += 1;
            if n < 4 { Err(std::io::Error::from_raw_os_error(32)) } else { Ok(n) }
        });
        assert_eq!(r.unwrap(), 4);
        let mut m = 0;
        let e = retry(|| -> std::io::Result<()> {
            m += 1;
            Err(std::io::Error::new(std::io::ErrorKind::NotFound, "gone"))
        });
        assert!(e.is_err());
        assert_eq!(m, 1, "a real error isn't retried");
    }

    #[test]
    fn a_request_runs_only_once() {
        let dir = std::env::temp_dir().join(format!("cubify_link_once_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut link = Link::open(dir.clone()).unwrap();
        link.seen.insert("0002".into());
        std::fs::write(dir.join("in/0002.json"), r#"{"cmd":"log"}"#).unwrap();
        let _ = link.poll();
        std::thread::sleep(POLL + Duration::from_millis(30));
        assert!(link.poll().is_none(), "already run once");
        assert!(!dir.join("in/0002.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
