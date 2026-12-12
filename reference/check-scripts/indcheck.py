import struct, sys
def check(d):
    o = d.index(b'MAT3'); offs = struct.unpack_from('>30I', d, o + 0xC); n = struct.unpack_from('>H', d, o + 8)[0]
    if not offs[3] or offs[3] - offs[2] <= 4:
        return dict(materials=n, indirect='none', ok=True)
    nxt = min([x for x in offs if x > offs[3]] + [struct.unpack_from('>I', d, o + 4)[0]])
    entries = (nxt - offs[3]) // 0x138
    nt = o + offs[2]; cnt = struct.unpack_from('>H', d, nt)[0]
    name_end = max(nt + so + d[nt + so:].index(b'\0') + 1 for so in (struct.unpack_from('>H', d, nt + 6 + 4 * i)[0] for i in range(cnt)))
    inside_names = o + offs[3] < name_end
    enabled = [i for i in range(n) if d[o + offs[3] + 0x138 * i] == 1]
    ok = entries >= n and not inside_names
    return dict(materials=n, indirect_entries=entries, table3_inside_name_table=inside_names, enabled=enabled, ok=ok)
if __name__ == '__main__':
    for p in sys.argv[1:]: print(p, check(open(p, 'rb').read()))
