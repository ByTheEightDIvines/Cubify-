//! When Cubify crashes, write what happened to crash.log (next to settings.json), so the cause can be found.
//! On the next start Cubify says where the log is.

use std::io::Write;
use std::path::PathBuf;

pub fn file() -> PathBuf {
    crate::theme::folder().parent().map(|p| p.join("crash.log")).unwrap_or_else(|| PathBuf::from("crash.log"))
}

fn marker() -> PathBuf {
    file().with_extension("new")
}

pub fn install() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let bt = std::backtrace::Backtrace::force_capture();
        let text = format!(
            "---- Cubify {} crashed (unix time {secs}) ----\n{info}\nthread: {}\n{bt}\n\n",
            env!("CARGO_PKG_VERSION"),
            std::thread::current().name().unwrap_or("?")
        );
        if let Some(dir) = file().parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file()) {
            let _ = f.write_all(text.as_bytes());
        }
        let _ = std::fs::write(marker(), b"1");
        default(info);
    }));
}

/// A message for the status bar if the last run crashed (once).
pub fn last_run() -> Option<String> {
    let m = marker();
    if !m.exists() {
        return None;
    }
    let _ = std::fs::remove_file(&m);
    Some(format!("Cubify closed unexpectedly last time. What happened is in {} (send that file to get it fixed)", file().display()))
}
