# Cubify web viewer

Cubify's View tab in a browser page: look around models, nothing to install, nothing edited or saved. It is the same
code as the program (`crates/cubify-app`), built for WebAssembly. It draws with WebGPU, or WebGL 2 where there is none.
Made for computers (mouse and keyboard); on a phone it loads a simpler version (pinch to zoom; turning with one finger does not work on every phone yet).

## Put it on a site

Copy the whole built folder to the site, for example as `/cubify-viewer/`, and embed it:

```html
<iframe src="/cubify-viewer/index.html" title="Cubify web viewer" loading="lazy" allowfullscreen
        style="width:100%; height:720px; border:0"></iframe>
```

- Keep all the files together, and serve them over `https` (or `localhost`): opening `index.html` as a file won't work.
- Serve `.wasm` as `application/wasm`, compressed (gzip or brotli): about 4.5 MB instead of 11 MB. Most hosts do both.
- Give it room: 1000 px wide or more shows the side panels; narrower starts with just the model.
- If the site sends a Content-Security-Policy, the viewer's page needs `script-src 'self' 'wasm-unsafe-eval'`.

Settings go in the address, e.g. `index.html?model=Lantern&start=1`:

| | |
|---|---|
| `start=1` | Start by itself (otherwise a click on "Try the viewer" loads it) |
| `model=Lantern` | The example to open first |
| `download=https://...` | Where "Get Cubify" goes (default: the GitHub releases page) |

## The example models

`models/models.json` lists them (the first opens at the start); put a `.glb`, `.bmd` or `.arc` of your own next to it and add a line. The ones that come
with it are made from nothing by `demo_models.py` (single models) and `demo_scenes.py` (whole stages, with a `view.json`
that says where to stand, the hour and how fast time passes). Don't put a game's own files on a public site.

What a visitor opens stays in their browser: nothing is uploaded.

## Build it

```
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130     # the wasm-bindgen version in Cargo.lock
npm i -g binaryen                                    # optional: wasm-opt, a smaller download
tools/web/build.sh                                   # makes dist/web
```
