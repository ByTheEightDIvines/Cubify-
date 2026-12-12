use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

pub const POLL: Duration = Duration::from_millis(200);

pub struct Link {
    pub dir: PathBuf,
    inbox: PathBuf,
    outbox: PathBuf,
    done: PathBuf,
    last_poll: Option<Instant>,
    sizes: HashMap<PathBuf, (u64, Instant)>,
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
        Ok(Self { dir, inbox, outbox, done, last_poll: None, sizes: HashMap::new() })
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
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let _ = std::fs::rename(&path, self.done.join(path.file_name().unwrap_or_default()));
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
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

pub fn write_image(img: &crate::image::Image, path: &Path) -> Result<(), String> {
    let tmp = path.with_extension("png.tmp");
    img.write_png(&tmp)?;
    let _ = std::fs::remove_file(path);
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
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
}
