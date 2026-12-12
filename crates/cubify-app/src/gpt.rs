use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

pub struct Job {
    pub child: Child,
    pub dir: PathBuf,
    pub prompt: String,
}

const SIZE: u32 = 1024;

fn instructions(prompt: &str, dir: &std::path::Path) -> String {
    let gen = dir.join("generated.png");
    format!(
        "You are working in Cubify (a 3D model editor that is open on this PC) through its MCP server \"cubify\".\n\
         The job: {prompt}\n\n\
         Do it like this:\n\
         1. Call the cubify tool `project` with no arguments to see which model is being edited and the camera.\n\
         2. Call the cubify tool `snapshot` with width={SIZE} height={SIZE}. That picture is exactly what the camera sees.\n\
            Do NOT move the camera from here until you have stamped.\n\
         3. Make a new {SIZE}x{SIZE} picture of the same view with the job done: same framing, same pose, same outline,\n\
            only the surface painting changed as asked. Keep everything that should not change looking exactly the same.\n\
            Save it as a PNG at: {gen}\n\
         4. Call the cubify tool `project` with picture=\"{gen_s}\", center=[0.5, 0.5], size=1, aspect=1, angle=0,\n\
            width={SIZE}, height={SIZE}, stamp=true. Every stamp becomes its own layer, so a bad one can be hidden or deleted.\n\
         5. Call `snapshot` again ({SIZE}x{SIZE}) to check the result and say in a few lines what changed and anything that\n\
            didn't land (faces facing away or hidden need another view: turn the camera with `camera`, then repeat 2-4).\n\
         Work only in this folder: {dir_s}\n",
        gen = gen.display(),
        gen_s = gen.display().to_string().replace('\\', "\\\\"),
        dir_s = dir.display(),
    )
}

pub fn start(prompt: &str) -> Result<Job, String> {
    let prompt = prompt.trim();
    if prompt.is_empty() {
        return Err("say what to paint, e.g.  gpt make the tunic dark red with gold trim".into());
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let dir = crate::theme::folder().parent().map(|p| p.to_path_buf()).unwrap_or_else(std::env::temp_dir).join("gpt").join(stamp.to_string());
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let text = instructions(prompt, &dir);
    let _ = std::fs::write(dir.join("prompt.txt"), &text);
    let log = std::fs::File::create(dir.join("codex.log")).map_err(|e| e.to_string())?;
    let log2 = log.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "codex"]);
        c
    } else {
        Command::new("codex")
    };
    cmd.args(["exec", "--skip-git-repo-check", "--full-auto", "-"]).current_dir(&dir).stdin(Stdio::piped()).stdout(log).stderr(log2);
    let mut child = cmd.spawn().map_err(|e| format!("can't start codex ({e}); is the Codex CLI installed and on PATH?"))?;
    if let Some(mut si) = child.stdin.take() {
        si.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(Job { child, dir, prompt: prompt.to_string() })
}

pub fn status(job: &mut Job) -> (bool, String) {
    match job.child.try_wait() {
        Ok(None) => (true, format!("working on \"{}\"  (log: {})", job.prompt, job.dir.join("codex.log").display())),
        Ok(Some(st)) => {
            let log = std::fs::read_to_string(job.dir.join("codex.log")).unwrap_or_default();
            let tail: Vec<&str> = log.lines().rev().take(12).collect();
            let tail: Vec<&str> = tail.into_iter().rev().collect();
            (false, format!("finished ({st}) \"{}\":\n{}", job.prompt, tail.join("\n")))
        }
        Err(e) => (false, format!("lost track of it: {e}")),
    }
}
