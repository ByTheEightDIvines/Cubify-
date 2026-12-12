import struct
def yaz0(d):
    if d[:4]!=b'Yaz0': return d
    n=struct.unpack('>I',d[4:8])[0]; o=bytearray(); s=16
    while len(o)<n:
        h=d[s]; s+=1
        for b in range(8):
            if len(o)>=n: break
            if h&(0x80>>b): o.append(d[s]); s+=1
            else:
                b1,b2=d[s],d[s+1]; s+=2; dist=((b1&15)<<8|b2)+1; c=b1>>4
                if c==0: c=d[s]+0x12; s+=1
                else: c+=2
                for _ in range(c): o.append(o[-dist])
    return bytes(o)
def rarc(d):
    d=yaz0(d); assert d[:4]==b'RARC',d[:4]
    ih=0x20; nn,no,fn,fo,_,so=struct.unpack('>IIIIII',d[ih:ih+24]); fo+=ih; so+=ih; data0=struct.unpack('>I',d[0xC:0x10])[0]+0x20
    files=[]
    for i in range(fn):
        e=fo+20*i; idx,h,typ,nameoff,off,sz=struct.unpack('>HHBxHII',d[e:e+16])
        nm=d[so+nameoff:d.index(b'\0',so+nameoff)].decode('latin1')
        if typ&2: continue
        files.append((nm,d[data0+off:data0+off+sz]))
    return files
