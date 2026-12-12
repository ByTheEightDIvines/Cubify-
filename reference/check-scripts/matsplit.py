import struct,sys
def secs(d):
    o=32; r=[]
    n=struct.unpack('>I',d[12:16])[0]
    for i in range(n):
        sz=struct.unpack('>I',d[o+4:o+8])[0]; r.append([d[o:o+4],bytearray(d[o:o+sz])]); o+=sz
    return r
def nhash(s):
    h=0
    for c in s: h=(h*3+c)&0xFFFF
    return h
def fix(d):
    S=secs(d); T={t:s for t,s in S}
    inf=T[b'INF1']; ho=struct.unpack('>I',inf[0x14:0x18])[0]
    nodes=[]; o=ho
    while True:
        t,i=struct.unpack('>HH',inf[o:o+4]); nodes.append([t,i,o]); o+=4
        if t==0: break
    m=T[b'MAT3']; n=struct.unpack('>H',m[8:10])[0]; offs=list(struct.unpack('>30I',m[12:132]))
    old_name_off=offs[2]; old_ind_off=offs[3]
    remap=list(struct.unpack(f'>{n}H',m[offs[1]:offs[1]+2*n]))
    nt=offs[2]; cnt=struct.unpack('>H',m[nt:nt+2])[0]
    names=[bytes(m[nt+struct.unpack('>H',m[nt+4+4*i+2:nt+4+4*i+4])[0]:]).split(b'\0')[0] for i in range(cnt)]
    seen=set(); pos=[0]; added=[]
    def walk(pJoint):
        cur=pJoint
        while True:
            t,i,off=nodes[pos[0]]
            if t==1: pos[0]+=1; walk(cur); continue
            if t==2: pos[0]+=1; return
            if t==0: return
            pos[0]+=1
            if t==0x10: cur=i
            elif t==0x11 and pJoint is not None:
                if (pJoint,i) in seen:
                    new=len(remap); remap.append(remap[i]); names.append(names[i])
                    struct.pack_into('>H',inf,off+2,new); added.append((pJoint,i,new))
                else: seen.add((pJoint,i))
    walk(None)
    if not added: return d,[]
    body=bytearray(m); body+=b'\0'*((-len(body))%4)
    offs[1]=len(body); body+=struct.pack(f'>{len(remap)}H',*remap); body+=b'\0'*((-len(body))%4)
    offs[2]=len(body); N=len(names)
    hdr=bytearray(struct.pack('>HH',N,0xFFFF)); strs=bytearray(); so=4+4*N
    for s in names:
        hdr+=struct.pack('>HH',nhash(s),so+len(strs)); strs+=s+b'\0'
    body+=hdr+strs
    had_ind = (offs[3]-old_name_off) & 0xFFFFFFFF > 4 and offs[3] != 0
    if had_ind:
        IND=0x138
        src=[i for i in range(len(remap))]
        for (j,i,new) in added: src[new]=src[i]
        body+=b'\0'*((-len(body))%4); new3=len(body)
        for k in range(len(remap)):
            o=old_ind_off+IND*src[k]; body+=m[o:o+IND]
        offs[3]=new3
    else:
        offs[3]=offs[2]
    body+=b'\0'*((-len(body))%32)
    struct.pack_into('>H',body,8,N); struct.pack_into('>30I',body,12,*offs); struct.pack_into('>I',body,4,len(body))
    for e in S:
        if e[0]==b'MAT3': e[1]=body
        if e[0]==b'INF1': e[1]=inf
    out=bytearray(d[:32])+b''.join(x for _,x in S); struct.pack_into('>I',out,8,len(out))
    return bytes(out),added
if __name__=='__main__':
    d=open(sys.argv[1],'rb').read(); out,added=fix(d); open(sys.argv[2],'wb').write(out)
    print(len(added),'listings given their own material entry:',added)
