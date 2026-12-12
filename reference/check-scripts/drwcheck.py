import struct, sys
def secs(d):
    o = 32; r = {}
    while o < len(d):
        sz = struct.unpack('>I', d[o + 4:o + 8])[0]; r[d[o:o + 4]] = d[o:o + sz]; o += sz
    return r
def check(d):
    T = secs(d); w = T[b'DRW1']; n = struct.unpack('>H', w[8:10])[0]; fo, io = struct.unpack('>II', w[12:20])
    flags = list(w[fo:fo + n]); idx = list(struct.unpack(f'>{n}H', w[io:io + 2 * n]))
    nevp = struct.unpack('>H', T[b'EVP1'][8:10])[0] if b'EVP1' in T else 0
    entry = n - nevp
    rigid = [k for k in range(n) if flags[k] == 0]; R = len([1 for k in range(n) if flags[k] == 0 and k < entry]) if nevp else n
    fullwgt = sum(1 for k in range(entry) if flags[k] == 0)
    canonical = flags == [0] * (n - 2 * nevp) + [1] * nevp + [1] * nevp and idx[n - 2 * nevp:] == list(range(nevp)) * 2
    overflow = max(0, (fullwgt + nevp) - entry)
    s = T[b'SHP1']; ns = struct.unpack('>H', s[8:10])[0]; so = struct.unpack('>8I', s[12:44]); shp, mtxidx, mtxdata = so[0], so[4], so[6]
    used = set()
    for i in range(ns):
        en = shp + i * 0x28; npk, ao, fmi = struct.unpack('>HHH', s[en + 2:en + 8])
        for k in range(npk):
            m = mtxdata + (fmi + k) * 8; u, mc, ms = struct.unpack('>HHI', s[m:m + 8])
            for j in range(mc):
                x = struct.unpack('>H', s[mtxidx + (ms + j) * 2: mtxidx + (ms + j) * 2 + 2])[0]
                if x != 0xFFFF: used.add(x)
    wrong = 0
    for x in used:
        if x >= entry: wrong += 1; continue
        if flags[x] == 1 and not (x >= fullwgt and idx[x] == x - fullwgt): wrong += 1
    return dict(drw=n, evp=nevp, canonical=canonical, overflow=overflow, wrong_slots=wrong, slots_used=sorted(used)[:6])
if __name__ == '__main__':
    for p in sys.argv[1:]: print(p.split('/')[-1], check(open(p, 'rb').read()))
