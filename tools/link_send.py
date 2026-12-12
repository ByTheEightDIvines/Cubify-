#!/usr/bin/env python3
import json, sys, time, os
d=os.environ.get('CUBIFY_LINK','/tmp/lnk')
def send(i,cmd,timeout=120):
    p=f'{d}/in/{i}.json'
    open(p+'.part','w').write(json.dumps(cmd)); os.rename(p+'.part',p)
    o=f'{d}/out/{i}.json'; t=time.time()
    while not os.path.exists(o):
        if time.time()-t>timeout: return {'timeout':True}
        time.sleep(0.2)
    return json.load(open(o))
if __name__=='__main__':
    print(json.dumps(send(sys.argv[1],json.loads(sys.argv[2]),int(sys.argv[3]) if len(sys.argv)>3 else 120),indent=1)[:4000])
