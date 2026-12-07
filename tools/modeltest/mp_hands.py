"""MediaPipe Hands on hidden pins: detect hands in that frame, take the one nearest the
interpolated guess; bias-corrected by the median offset seen at the kept pins."""
import sys, json, cv2, numpy as np, mediapipe as mp
from mediapipe.tasks import python as mpp
from mediapipe.tasks.python import vision
from common import *

pins_path, section, frames_dir, task = sys.argv[1:5]
out_path = sys.argv[5]
pins, aspect = load_pins(pins_path, int(section))
lm = vision.HandLandmarker.create_from_options(vision.HandLandmarkerOptions(
    base_options=mpp.BaseOptions(model_asset_path=task), num_hands=2,
    min_hand_detection_confidence=0.3, min_hand_presence_confidence=0.3))
cache = {}
def hands_at(f):
    if f in cache: return cache[f]
    im = cv2.imread(f'{frames_dir}/{f:06d}.jpg')
    r = lm.detect(mp.Image(image_format=mp.ImageFormat.SRGB, data=cv2.cvtColor(im, cv2.COLOR_BGR2RGB)))
    res = []
    for h in r.hand_landmarks:
        xs = [p.x for p in h]; ys = [p.y for p in h]
        res.append(((min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2, max(xs) - min(xs), max(ys) - min(ys)))
    cache[f] = res; return res
rows = []
for kind in ('left', 'right'):
    if kind not in pins: continue
    for n in counts_for(len(pins[kind])):
        kept, hidden = split(pins[kind], n)
        # bias: Tim's box centre minus landmark-box centre at kept pins where a hand is found near
        dxs, dys = [], []
        for k in kept[::max(1, len(kept) // 40)]:
            hs = hands_at(k[0])
            if hs:
                h = min(hs, key=lambda h: (h[0] - k[1]) ** 2 + (h[1] - k[2]) ** 2)
                if ((h[0] - k[1]) ** 2 + (h[1] - k[2]) ** 2) ** .5 < 0.25: dxs.append(k[1] - h[0]); dys.append(k[2] - h[1])
        bx = float(np.median(dxs)) if dxs else 0; by = float(np.median(dys)) if dys else 0
        sc = {'interp': 0, 'mp': 0, 'mp_or_interp': 0}; found = 0
        for t in hidden:
            g = interp(kept, t[0]); hs = hands_at(t[0])
            sc['interp'] += hit(g, t, aspect)
            p = None
            if hs:
                h = min(hs, key=lambda h: (h[0] - g[0]) ** 2 + (h[1] - g[1]) ** 2)
                if ((h[0] - g[0]) ** 2 + (h[1] - g[1]) ** 2) ** .5 < 0.3: p = (h[0] + bx, h[1] + by); found += 1
            sc['mp'] += hit(p, t, aspect) if p else 0
            sc['mp_or_interp'] += hit(p or g, t, aspect)
        m = len(hidden)
        rows.append(dict(part=kind, kept=len(kept), hidden=m, found=found / m, **{k: v / m for k, v in sc.items()}))
        print(rows[-1], flush=True)
json.dump(rows, open(out_path, 'w'), indent=1)
