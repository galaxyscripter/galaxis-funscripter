"""SAM 2 on stretches between kept pins: box prompts at both ends, mask propagates, centre of the
mask box (plus the offset between Tim's box and the mask box at the prompts) is the guess.
usage: sam2_run.py pins.json section frames_dir ckpt cfg out.json parts configs max_stretches stride"""
import sys, os, json, time, shutil, tempfile, numpy as np, torch, cv2
from sam2.build_sam import build_sam2_video_predictor
from common import *
pins_path, section, frames_dir, ckpt, cfg, out_path, parts, configs, max_n, stride = sys.argv[1:11]
parts = parts.split(','); max_n = int(max_n); stride = int(stride)
torch.set_num_threads(int(os.environ.get('THREADS', '4')))
pins, aspect = load_pins(pins_path, int(section))
pred = build_sam2_video_predictor(cfg, ckpt, device='cpu')
W, H = 640, 360
def mask_box(m):
    ys, xs = np.where(m)
    if len(xs) < 4: return None
    return ((xs.min() + xs.max()) / 2 / W, (ys.min() + ys.max()) / 2 / H)
def run_stretch(a, b):
    fa, fb = a[0], b[0]
    fr = list(range(fa, fb + 1, stride));
    if fr[-1] != fb: fr.append(fb)
    d = tempfile.mkdtemp(dir='/dev/shm')
    for i, f in enumerate(fr): os.symlink(os.path.abspath(f'{frames_dir}/{f:06d}.jpg'), f'{d}/{i:05d}.jpg')
    st = pred.init_state(video_path=d, offload_video_to_cpu=True, offload_state_to_cpu=True)
    def box(p): return np.array([(p[1] - p[3] / 2) * W, (p[2] - p[4] / 2) * H, (p[1] + p[3] / 2) * W, (p[2] + p[4] / 2) * H], dtype=np.float32)
    off = {}
    for idx, p in ((0, a), (len(fr) - 1, b)):
        _, _, ml = pred.add_new_points_or_box(st, frame_idx=idx, obj_id=1, box=box(p))
        c = mask_box((ml[0, 0] > 0).cpu().numpy())
        off[idx] = (p[1] - c[0], p[2] - c[1]) if c else (0, 0)
    res = {}
    for i, _, ml in pred.propagate_in_video(st):
        c = mask_box((ml[0, 0] > 0).cpu().numpy())
        w = i / max(1, len(fr) - 1); o = ((1 - w) * off[0][0] + w * off[len(fr) - 1][0], (1 - w) * off[0][1] + w * off[len(fr) - 1][1])
        res[fr[i]] = (c[0] + o[0], c[1] + o[1]) if c else None
    pred.reset_state(st); shutil.rmtree(d)
    return res
rows = []
for kind in parts:
    if kind not in pins: continue
    for n in [int(x) for x in configs.split(',')]:
        if n > len(pins[kind]) - 1: continue
        kept, hidden = split(pins[kind], n)
        t0 = time.time(); sc = {'interp': 0, 'sam2': 0, 'sam2_or_interp': 0}; m = 0; fell = 0; frames_run = 0
        for a, b, hs in stretches(kept, hidden, max_n):
            res = run_stretch(a, b); frames_run += (b[0] - a[0]) // stride
            for t in hs:
                near = min(res, key=lambda f: abs(f - t[0])); g = interp(kept, t[0]); p = res[near]
                sc['interp'] += hit(g, t, aspect); sc['sam2'] += hit(p, t, aspect) if p else 0; sc['sam2_or_interp'] += hit(p or g, t, aspect); m += 1; fell += p is None
        if m:
            rows.append(dict(part=kind, kept=len(kept), scored=m, lost=fell / m, secs=round(time.time() - t0), frames_run=frames_run, **{k: v / m for k, v in sc.items()}))
            print(rows[-1], flush=True); json.dump(rows, open(out_path, 'w'), indent=1)
