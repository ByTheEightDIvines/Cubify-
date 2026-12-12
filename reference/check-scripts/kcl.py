import struct, numpy as np
def load(d):
    po,no,pr,oc=struct.unpack('>IIII',d[0:16]); thick=struct.unpack('>f',d[16:20])[0]
    npos=(no-po)//12; P=np.frombuffer(d[po:po+12*npos],dtype='>f4').reshape(-1,3).astype(np.float64)
    nn=(pr+0x10-no)//12; N=np.frombuffer(d[no:no+12*nn],dtype='>f4').reshape(-1,3).astype(np.float64)
    tris=[]; o=pr+0x10
    while o+0x10<=oc:
        h,pi,fn,e1,e2,e3,at=struct.unpack('>fHHHHHH',d[o:o+16]); o+=16
        try:
            A=P[pi]; FN=N[fn]; E1,E2,E3=N[e1],N[e2],N[e3]
            CA=np.cross(E1,FN); CB=np.cross(E2,FN)
            B=A+CB*(h/np.dot(CB,E3)); C=A+CA*(h/np.dot(CA,E3))
            tris.append((A,B,C,at))
        except Exception: pass
    return tris
def ray_down(tris,x,y,z,top=300,depth=3000):
    hits=[]
    for A,B,C,at in tris:
        v0=C-A; v1=B-A; v2=np.array([x,0,z])-np.array([A[0],0,A[2]])
        d00=v0[0]*v0[0]+v0[2]*v0[2]; d01=v0[0]*v1[0]+v0[2]*v1[2]; d11=v1[0]*v1[0]+v1[2]*v1[2]
        d20=v2[0]*v0[0]+v2[2]*v0[2]; d21=v2[0]*v1[0]+v2[2]*v1[2]; den=d00*d11-d01*d01
        if abs(den)<1e-9: continue
        u=(d11*d20-d01*d21)/den; v=(d00*d21-d01*d20)/den
        if u>=-1e-4 and v>=-1e-4 and u+v<=1+1e-4:
            hy=A[1]+u*v0[1]+v*v1[1]
            if y-depth<=hy<=y+top: hits.append((round(hy,1),at,tuple(np.round(A)),tuple(np.round(B)),tuple(np.round(C))))
    return sorted(hits,reverse=True)
def nearest(tris,x,y,z,n=6):
    out=[]
    for A,B,C,at in tris:
        cen=(A+B+C)/3; out.append((float(np.hypot(cen[0]-x,cen[2]-z)),round(cen[1]),at,tuple(np.round(A)),tuple(np.round(B)),tuple(np.round(C))))
    return sorted(out)[:n]
