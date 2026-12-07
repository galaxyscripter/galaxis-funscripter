"""YOLO11 pose (COCO person keypoints, ready-made) as a stand-in for head (nose) and hands (wrists).
Ultralytics is AGPL: test only. usage: yolo_pose.py pins.json section frames_dir weights out.json"""
import sys, json, numpy as np
from ultralytics import YOLO
from common import *
pins_path, section, frames_dir, weights, out_path = sys.argv[1:6]
pins, aspect = load_pins(pins_path, int(section)); m = YOLO(weights); cache = {}
KP = {'head': [0], 'left': [9, 10], 'right': [9, 10]}   # nose; both wrists (identity chosen by nearness to the guess)
def pts(f, ids):
    if f not in cache:
        r = m(f'{frames_dir}/{f:06d}.jpg', verbose=False, imgsz=640)[0]
        cache[f] = [] if r.keypoints is None else [(float(x) / r.orig_shape[1], float(y) / r.orig_shape[0]) for person in r.keypoints.xy.cpu().numpy() for i in ids for x, y in [person[i]] if x > 0 or y > 0]
    return cache[f]
rows = []
for kind in ('head', 'left', 'right'):
    if kind not in pins: continue
    for n in counts_for(len(pins[kind])):
        if n > len(pins[kind]) - 1: continue
        kept, hidden = split(pins[kind], n)
        dx, dy = [], []
        for k in kept[::max(1, len(kept) // 30)]:
            c = pts(k[0], KP[kind]); g = (k[1], k[2])
            if c:
                p = min(c, key=lambda p: (p[0] - g[0]) ** 2 + (p[1] - g[1]) ** 2)
                if ((p[0] - g[0]) ** 2 + (p[1] - g[1]) ** 2) ** .5 < .25: dx.append(g[0] - p[0]); dy.append(g[1] - p[1])
        bx = float(np.median(dx)) if dx else 0; by = float(np.median(dy)) if dy else 0
        sc = {'interp': 0, 'yolo': 0, 'yolo_or_interp': 0}; found = 0
        for t in hidden:
            g = interp(kept, t[0]); c = pts(t[0], KP[kind]); p = None
            if c:
                q = min(c, key=lambda q: (q[0] - g[0]) ** 2 + (q[1] - g[1]) ** 2)
                if ((q[0] - g[0]) ** 2 + (q[1] - g[1]) ** 2) ** .5 < .3: p = (q[0] + bx, q[1] + by); found += 1
            sc['interp'] += hit(g, t, aspect); sc['yolo'] += hit(p, t, aspect) if p else 0; sc['yolo_or_interp'] += hit(p or g, t, aspect)
        k = len(hidden); rows.append(dict(part=kind, kept=len(kept), hidden=k, found=found / k, **{a: b / k for a, b in sc.items()})); print(rows[-1], flush=True)
json.dump(rows, open(out_path, 'w'), indent=1)
