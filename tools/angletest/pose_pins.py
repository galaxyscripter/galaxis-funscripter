"""DWPose whole-body (133 kps) at every pinned frame of the given sections. usage: pose_pins.py tracking.json video out.json sid..."""
import sys, json, cv2, numpy as np
from rtmlib import Wholebody
pj, video, out = sys.argv[1:4]; sids = set(map(int, sys.argv[4:]))
d = json.load(open(pj))
frames = sorted({p['frame'] for s in d['sections'] if s['id'] in sids for p in s['pins']})
wb = Wholebody(det=sys.argv[0].rsplit('/',1)[0]+'/yolox_l.onnx', det_input_size=(640, 640), pose=sys.argv[0].rsplit('/',1)[0]+'/dw-ll_ucoco_384.onnx', pose_input_size=(288, 384), backend='onnxruntime', device='cpu')
cap = cv2.VideoCapture(video); res = {}; pos = -1
for f in frames:
    if f - pos > 90 or f < pos: cap.set(cv2.CAP_PROP_POS_FRAMES, f); pos = f
    while pos < f: cap.grab(); pos += 1
    ok, im = cap.read(); pos += 1
    if not ok: continue
    H, W = im.shape[:2]
    k, s = wb(im)
    res[f] = [np.round(np.c_[kp[:, 0] / W, kp[:, 1] / H, sc], 3).tolist() for kp, sc in zip(k, s)]
    if len(res) % 50 == 0: print(len(res), '/', len(frames), flush=True); json.dump(res, open(out, 'w'))
json.dump(res, open(out, 'w')); print('done', len(res))
