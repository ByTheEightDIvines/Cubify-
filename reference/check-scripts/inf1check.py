import struct,collections
def sec(d,tag):
    n=struct.unpack('>I',d[12:16])[0]; o=32
    for i in range(n):
        t=d[o:o+4]; sz=struct.unpack('>I',d[o+4:o+8])[0]
        if t==tag: return d[o:o+sz],o
        o+=sz
    return None,None
def dup_under_joint(d):
    s,_=sec(d,b'INF1')
    if s is None: return None
    ho=struct.unpack('>I',s[0x14:0x18])[0]; o=ho
    nodes=[]
    while True:
        t,i=struct.unpack('>HH',s[o:o+4]); o+=4
        nodes.append((t,i))
        if t==0: break
    added=collections.Counter(); pos=[0]
    def walk(pJoint):
        cur=pJoint
        while True:
            t,i=nodes[pos[0]]
            if t==1: pos[0]+=1; walk(cur); continue
            if t==2: pos[0]+=1; return
            if t==0: return
            pos[0]+=1
            if t==0x10: cur=i
            elif t==0x11 and pJoint is not None: added[(pJoint,i)]+=1
    walk(None)
    return [k for k,v in added.items() if v>1], sum(added.values())
def ind_ok(d):
    m,_=sec(d,b'MAT3')
    if m is None: return (False,0,0,True)
    n=struct.unpack('>H',m[8:10])[0]; offs=struct.unpack('>30I',m[12:132])
    if offs[3]==0 or ((offs[3]-offs[2])&0xFFFFFFFF)<=4: return (False,0,n,True)
    nxt=min([o for o in offs if o>offs[3]]+[len(m)])
    room=(nxt-offs[3])//0x138
    return (True,room,n,room>=n)
