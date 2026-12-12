import sys, json, glob, os
from playwright.sync_api import sync_playwright
files = sorted(glob.glob(os.path.join(sys.argv[1], '*.wgsl')))
srcs = {os.path.basename(f): open(f).read() for f in files}
with sync_playwright() as p:
    b = p.chromium.launch(executable_path='/usr/bin/google-chrome', args=['--enable-unsafe-webgpu', '--use-webgpu-adapter=swiftshader', '--enable-features=Vulkan', '--use-angle=swiftshader', '--headless=new', '--enable-dawn-features=allow_unsafe_apis', '--disable-dawn-features=disallow_unsafe_apis'])
    pg = b.new_page()
    pg.goto('file:///tmp/blank.html')
    res = pg.evaluate('''async (srcs) => {
      if (!navigator.gpu) return {error: 'no navigator.gpu'};
      const ad = await navigator.gpu.requestAdapter(); if (!ad) return {error: 'no adapter'};
      const dev = await ad.requestDevice(); const out = {};
      for (const [k, src] of Object.entries(srcs)) {
        dev.pushErrorScope('validation');
        const m = dev.createShaderModule({code: src});
        const info = await m.getCompilationInfo();
        const e = await dev.popErrorScope();
        const msgs = info.messages.filter(x => x.type === 'error').map(x => `${x.lineNum}:${x.linePos} ${x.message}`);
        if (e) msgs.push('scope: ' + e.message);
        out[k] = msgs;
      }
      return out; }''', srcs)
    b.close()
if 'error' in res: print(res['error']); sys.exit(2)
bad = {k: v for k, v in res.items() if v}
print(f'{len(res)} checked, {len(bad)} with errors')
for k, v in list(bad.items())[:5]:
    print('==', k); print('\n'.join(v[:5]))
