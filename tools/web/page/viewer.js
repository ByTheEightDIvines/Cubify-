// The page's side of the Cubify web viewer. Settings are in the address:
//   ?start=1            start right away (without it, a click starts it: nothing big loads until then)
//   ?model=Lantern      which example to open first (a name from models/models.json)
//   ?download=<address> where "Get Cubify" goes
import init, { start, open_files } from "./cubify.js";

const Q = new URLSearchParams(location.search);
const $ = (id) => document.getElementById(id);
const RELEASES = "https://github.com/ByTheEightDIvines/Cubify-/releases";
let demos = [], running = false;

function say(text, bad) {
  $("note").textContent = text;
  $("cover").classList.toggle("bad", !!bad);
  $("cover").hidden = false;
}

function downloadAddress() {
  try {
    const u = new URL(Q.get("download") || RELEASES, location.href);
    return u.protocol === "https:" || u.origin === location.origin ? u.href : RELEASES;
  } catch { return RELEASES; }
}

async function openAll(files, fresh) {
  const got = await Promise.all(files.map(async (f) => [f.path, new Uint8Array(await f.blob.arrayBuffer())]));
  if (got.length) open_files(got.map((g) => g[0]), got.map((g) => g[1]), fresh);
}

function pick(folder) {
  const i = document.createElement("input");
  i.type = "file";
  i.multiple = true;
  if (folder) i.webkitdirectory = true;
  i.onchange = () => openAll([...i.files].map((f) => ({ path: f.webkitRelativePath || f.name, blob: f })), true);
  i.click();
}

// a dropped folder is walked (a stage: STG_00.arc and its rooms)
async function walk(entry, into) {
  if (entry.isFile) {
    into.push({ path: entry.fullPath.replace(/^\//, ""), blob: await new Promise((ok, no) => entry.file(ok, no)) });
  } else if (entry.isDirectory) {
    const r = entry.createReader();
    for (;;) {
      const some = await new Promise((ok, no) => r.readEntries(ok, no));
      if (!some.length) break;
      for (const e of some) await walk(e, into);
    }
  }
}

// what the viewer calls (crates/cubify-app/src/web.rs)
globalThis.cubifyPage = {
  pickFiles: () => pick(false),
  pickFolder: () => pick(true),
  openDemo: async (k) => {
    try {
      const files = await Promise.all(demos[k].files.map(async (path) => {
        const r = await fetch("models/" + path);
        if (!r.ok) throw new Error(path + ": " + r.status);
        return { path, blob: await r.blob() };
      }));
      await openAll(files, true);
    } catch (e) { console.error("example model:", e); }
  },
  download: () => window.open(downloadAddress(), "_blank", "noopener"),
  crashed: (why) => { running = false; say("The viewer stopped. Reload the page to try again.", true); console.error(why); },
};

async function begin() {
  if (running) return;
  running = true;
  $("go").hidden = true;
  $("note").textContent = "Loading…";
  try {
    const list = fetch("models/models.json").then((r) => (r.ok ? r.json() : [])).catch(() => []);
    await init({ module_or_path: new URL("cubify_bg.wasm", import.meta.url) });
    demos = await list;
    await start("cubify", demos.map((d) => d.name));
    $("cover").hidden = true;
    $("cubify").focus();
    const want = (Q.get("model") || "").toLowerCase();
    const k = Math.max(0, demos.findIndex((d) => d.name.toLowerCase() === want));
    if (demos.length) await cubifyPage.openDemo(k);
  } catch (e) {
    running = false;
    console.error(e);
    say("This browser can't show the viewer (it needs WebGPU or WebGL 2). Try a current Chrome, Edge, Firefox or Safari.", true);
  }
}

addEventListener("dragover", (e) => { e.preventDefault(); e.stopImmediatePropagation(); }, true);
addEventListener("drop", async (e) => {
  e.preventDefault();
  e.stopImmediatePropagation();
  if (!running) return;
  const plain = [...e.dataTransfer.files], entries = [...e.dataTransfer.items].map((i) => i.webkitGetAsEntry?.()).filter(Boolean), files = [];
  for (const x of entries) await walk(x, files);
  await openAll(files.length ? files : plain.map((f) => ({ path: f.name, blob: f })), true);
}, true);

$("go").onclick = begin;
if (Q.get("start") === "1") begin();
