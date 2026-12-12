import sys, struct
def sec(d, tag):
    o = d.find(tag)
    return None if o < 0 else d[o:o + struct.unpack_from('>I', d, o + 4)[0]]
def names(m, off):
    c = struct.unpack_from('>H', m, off)[0]; out = []
    for i in range(c):
        so = struct.unpack_from('>HH', m, off + 4 + 4 * i)[1]; e = m.index(b'\0', off + so); out.append(m[off + so:e].decode('latin1'))
    return out
def check(path):
    d = open(path, 'rb').read(); m = sec(d, b'MAT3'); bad = 0
    if m is None: print(path, 'no MAT3'); return 0
    offs = struct.unpack_from('>30I', m, 0xC); n = struct.unpack_from('>H', m, 8)[0]
    rem = struct.unpack_from('>%dH' % n, m, offs[1]); nm = names(m, offs[2])
    for i in range(n):
        e = m[offs[0] + 0x14C * rem[i]: offs[0] + 0x14C * (rem[i] + 1)]
        nts = m[offs[19] + e[4]] if offs[19] else 0
        bound = {s for s in range(8) if struct.unpack_from('>H', e, 0x84 + 2 * s)[0] != 0xFFFF}
        maps = []
        for k in range(nts):
            oi = struct.unpack_from('>H', e, 0xBC + 2 * k)[0]
            if oi == 0xFFFF: continue
            tc, tm, ch = struct.unpack_from('>BBB', m, offs[16] + 4 * oi)
            if tm != 0xFF: maps.append(tm & 7)
        missing = sorted(set(maps) - bound)
        ac = struct.unpack_from('>H', e, 0x146)[0]
        acd = m[offs[24] + 8 * ac: offs[24] + 8 * ac + 8] if offs[24] and ac != 0xFFFF else b''
        cut = bool(acd) and not (acd[0] == 7 and acd[3] == 7)
        st = 'FAIL unbound texmap %s' % missing if missing else 'ok'
        if missing: bad += 1
        print(f'{path}: {i:3d} {nm[i][:28]:28s} stages {nts} samples {sorted(set(maps))} binds {sorted(bound)} '
              f'{"cut-out" if cut else "no-alpha-test"} {"translucent" if e[0] == 4 else "opaque"}  {st}')
    return bad
if __name__ == '__main__':
    total = sum(check(p) for p in sys.argv[1:])
    print('FAILED materials:', total); sys.exit(1 if total else 0)
