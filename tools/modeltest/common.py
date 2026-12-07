"""Shared data + scoring for the pretrained-model tests (docs/model-tests-plan.md).
Pins come from a saved tracking json (sections[].pins[].parts[]: kind, rect=[x,y,w,h] top-left, normalised)."""
import json, numpy as np

def load_pins(path, section):
    d = json.load(open(path))
    s = [s for s in d['sections'] if s['id'] == section][0]
    out = {}
    for p in s['pins']:
        for q in p['parts']:
            if q['gone']: continue
            x, y, w, h = q['rect']
            out.setdefault(q['kind'], []).append((p['frame'], x + w / 2, y + h / 2, w, h))
    for k in out: out[k].sort()
    return out, d['w'] / d['h']

def split(pins, n):
    """Keep n evenly spaced pins (first and last included); the rest are hidden and scored."""
    n = min(n, len(pins))
    idx = set(np.linspace(0, len(pins) - 1, n).round().astype(int).tolist())
    return [p for i, p in enumerate(pins) if i in idx], [p for i, p in enumerate(pins) if i not in idx]

def interp(kept, f):
    """Straight-line guess between the kept pins around frame f (the do-nothing baseline)."""
    fr = [k[0] for k in kept]
    return (float(np.interp(f, fr, [k[1] for k in kept])), float(np.interp(f, fr, [k[2] for k in kept])))

def hit(pred, truth, aspect, frac=0.25):
    """Hit = predicted centre within frac of the truth box's longer side (measured in pixels)."""
    dx = (pred[0] - truth[1]) * aspect; dy = pred[1] - truth[2]
    size = max(truth[3] * aspect, truth[4])
    return (dx * dx + dy * dy) ** 0.5 / size <= frac

def counts_for(total):
    return sorted({max(2, int(total * .75)), 100, 50, 25} & set(range(2, total + 1)) | ({total} if total < 25 else set()))

import random
def stretches(kept, hidden, max_n, seed=1):
    """Stretches = pairs of consecutive kept pins that have hidden pins between; at most max_n, seeded."""
    out = []
    for a, b in zip(kept, kept[1:]):
        hs = [h for h in hidden if a[0] < h[0] < b[0]]
        if hs: out.append((a, b, hs))
    random.Random(seed).shuffle(out)
    return sorted(out[:max_n], key=lambda s: s[0][0])

def fuse(fwd, bwd, fa, fb, f):
    """Blend a forward guess (from kept pin at fa) and a backward guess (from fb) by nearness."""
    w = (f - fa) / max(1, fb - fa)
    return ((1 - w) * fwd[0] + w * bwd[0], (1 - w) * fwd[1] + w * bwd[1])
