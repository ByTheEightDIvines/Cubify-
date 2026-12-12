import struct
def replace(arc, name, newdata):
    d=bytearray(arc); assert d[:4]==b'RARC'
    hdr_size,data_off,data_len,mram,aram=struct.unpack('>IIIII',d[0x08:0x1C])
    ih=0x20; nn,no,fn,fo,_,so=struct.unpack('>IIIIII',d[ih:ih+24]); fo+=ih; so+=ih; data0=data_off+0x20
    ents=[]
    for i in range(fn):
        e=fo+20*i; idx,h,typ,nameoff,off,sz=struct.unpack('>HHBxHII',d[e:e+16])
        nm=d[so+nameoff:d.index(b'\0',so+nameoff)].decode('latin1'); ents.append((e,typ,nm,off,sz))
    tgt=[x for x in ents if x[2]==name and not (x[1]&2)]; assert len(tgt)==1
    e,typ,nm,off,sz=tgt[0]
    oldspan=(sz+31)&~31; newspan=(len(newdata)+31)&~31; delta=newspan-oldspan
    pad=bytes(newspan-len(newdata))
    out=d[:data0+off]+bytes(newdata)+pad+d[data0+off+oldspan:]
    struct.pack_into('>I',out,e+12,len(newdata))
    for (e2,t2,n2,o2,s2) in ents:
        if not (t2&2) and o2>off: struct.pack_into('>I',out,e2+8,o2+delta)
    struct.pack_into('>I',out,0x04,len(out))
    struct.pack_into('>I',out,0x10,data_len+delta)
    if mram: struct.pack_into('>I',out,0x14,mram+delta)
    return bytes(out)
