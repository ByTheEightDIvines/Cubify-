import sys, json
from playwright.sync_api import sync_playwright
J = json.load(open(sys.argv[1]))
with sync_playwright() as p:
    b = p.chromium.launch(executable_path='/usr/bin/google-chrome', args=['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'])
    W, H = J.get('size', [1400, 900])
    pg = b.new_page(viewport={'width': W + 270, 'height': H})
    msgs = []; pg.on('console', lambda m: msgs.append(m.text)); pg.on('pageerror', lambda e: msgs.append('PAGEERROR ' + str(e)))
    pg.goto('file://' + J.get('page', '/home/claude/viewer/viewer.html'))
    pg.wait_for_function('window.V && window.V.ready')
    if J.get('files'):
        pg.set_input_files('#open', J['files'])
        pg.wait_for_function('V.loadedSets >= 1 && !V.busy', timeout=600000)
    for st in J.get('steps', []):
        if st.get('js'): pg.evaluate('async () => { await V.run(%s) }' % json.dumps(st['js']))
        if st.get('out'): pg.wait_for_timeout(300); pg.screenshot(path=st['out'], clip={'x': 270, 'y': 0, 'width': W, 'height': H}) if not st.get('full') else pg.screenshot(path=st['out'])
    print('\n'.join(x for x in msgs if 'error' in x.lower() or 'loaded' in x.lower())[:3000])
    b.close()
