"""Writes a Finder .DS_Store for a disk image: window and where each item lies. Written here rather than by
Finder, whose own files can name the user. Format: https://metacpan.org/dist/Mac-Finder-DSStore/view/DSStoreFormat.pod"""
import plistlib, struct, sys, os, json, time

def entry(name, code, kind, value):
    n = name.encode('utf-16-be')
    out = struct.pack('>I', len(name)) + n + code.encode() + kind.encode()
    if kind == 'blob': out += struct.pack('>I', len(value)) + value
    elif kind == 'long': out += struct.pack('>I', value)
    elif kind == 'bool': out += struct.pack('>B', value)
    elif kind == 'type': out += value.encode()
    return out

def write(out, recs):
    recs.sort(key=lambda r: (r[0].lower(), r[1]))
    leaf = struct.pack('>II', 0, len(recs)) + b''.join(entry(*r) for r in recs)
    assert len(leaf) <= 4096
    # Buddy allocator over 2^31 bytes: header 32 at 0, then the root block, DSDB header and the leaf.
    free = {i: [] for i in range(32)}
    free[31] = [0]
    def alloc(k):
        j = k
        while not free[j]: j += 1
        off = free[j].pop(0)
        while j > k:
            j -= 1
            free[j].append(off + (1 << j)); free[j].sort()
        return off
    alloc(5)
    root, dsdb, node = alloc(11), alloc(5), alloc(12)
    addr = [root | 11, dsdb | 5, node | 12]
    r = struct.pack('>II', len(addr), 0) + b''.join(struct.pack('>I', a) for a in addr) + b'\0' * 4 * (256 - len(addr))
    r += struct.pack('>I', 1) + bytes([4]) + b'DSDB' + struct.pack('>I', 1)
    for k in range(32): r += struct.pack('>I', len(free[k])) + b''.join(struct.pack('>I', o) for o in free[k])
    assert len(r) <= 2048
    d = struct.pack('>IIIII', 2, 0, len(recs), 1, 0x1000)
    size = node + 4096
    buf = bytearray(4 + size)
    buf[0:4] = b'\0\0\0\1'
    buf[4:36] = b'Bud1' + struct.pack('>III', root, 2048, root) + b'\0' * 16
    for off, data in ((root, r), (dsdb, d), (node, leaf)): buf[4 + off:4 + off + len(data)] = data
    open(out, 'wb').write(bytes(buf))

if __name__ == '__main__':
    o = json.loads(sys.argv[1])
    w, h = o['size']
    view = {'backgroundType': 1,
            'iconSize': 96.0, 'textSize': 13.0, 'labelOnBottom': True, 'gridSpacing': 100.0, 'arrangeBy': 'none',
            'showIconPreview': False, 'showItemInfo': False, 'gridOffsetX': 0.0, 'gridOffsetY': 0.0, 'viewOptionsVersion': 1}
    win = {'ContainerShowSidebar': False, 'ShowSidebar': False, 'ShowStatusBar': False, 'ShowTabView': False, 'ShowToolbar': False,
           'ShowPathbar': False, 'PreviewPaneVisibility': False, 'SidebarWidth': 0, 'WindowBounds': '{{200, 140}, {%d, %d}}' % (w, h)}
    recs = [('.', 'bwsp', 'blob', plistlib.dumps(win, fmt=plistlib.FMT_BINARY)), ('.', 'icvp', 'blob', plistlib.dumps(view, fmt=plistlib.FMT_BINARY)),
            ('.', 'vSrn', 'long', 1)]
    for name, (x, y) in o['items'].items():
        recs.append((name, 'Iloc', 'blob', struct.pack('>II', x, y) + b'\xff\xff\xff\xff\xff\xff\0\0'))
    write(o['out'], recs)
