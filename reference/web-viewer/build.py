import glob
s=open('/home/claude/viewer/shell.html').read()
js='const ACTORS = '+open('/home/claude/viewer/actors.json').read()+';\n'+'\n'.join(open(f).read() for f in sorted(glob.glob('/home/claude/viewer/src/*.js')))
open('/home/claude/viewer/viewer.html','w').write(s.replace('/*SCRIPTS*/',js)); print('built', len(js))
