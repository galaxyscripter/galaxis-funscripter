"""CoTracker3 (offline) on stretches between kept pins: a small cluster of points inside each kept pin's
box is tracked forward from the left pin and backward from the right pin (backward_tracking), the
cluster centre (median of tracked points minus their box offsets) is the guess, blended by nearness.
Needs ct/ (cotracker code) on PYTHONPATH. Non-commercial weights (CC-BY-NC-4.0): research only.
usage: cotracker_run.py pins.json section frames_dir ckpt out.json parts configs max_stretches stride"""
import sys, os, json, time, numpy as np, torch, cv2
from cotracker.predictor import CoTrackerPredictor
from common import *
pins_path, section, frames_dir, ckpt, out_path, parts, configs, max_n, stride = sys.argv[1:10]
max_n = int(max_n); stride = int(stride)
torch.set_num_threads(int(os.environ.get('THREADS', '4')))
pins, aspect = load_pins(pins_path, int(section))
model = CoTrackerPredictor(checkpoint=ckpt, offline=True, window_len=60)
SW, SH = 384, 216          # tracked at the engine's size
OFFS = [(0, 0), (-.25, 0), (.25, 0), (0, -.25), (0, .25)]
DIS = {}
PINLOG = []   # per hidden pin: part, kept, error (box sizes), disagreement (picture heights) -> 'unsure' signal test
def run_stretch(a, b):
    DIS.clear()
    fa, fb = a[0], b[0]
    st = max(stride, -(-(fb - fa) // 90))   # long gaps: coarser step so memory stays bounded
    fr = list(range(fa, fb + 1, st))
    if fr[-1] != fb: fr.append(fb)
    vid = np.stack([cv2.resize(cv2.cvtColor(cv2.imread(f'{frames_dir}/{f:06d}.jpg'), cv2.COLOR_BGR2RGB), (SW, SH)) for f in fr])
    vid = torch.from_numpy(vid).permute(0, 3, 1, 2)[None].float()
    q = []
    for t, p in ((0, a), (len(fr) - 1, b)):
        for ox, oy in OFFS: q.append([t, (p[1] + ox * p[3]) * SW, (p[2] + oy * p[4]) * SH])
    with torch.no_grad():
        tr, vis = model(vid, queries=torch.tensor(q, dtype=torch.float32)[None], backward_tracking=True)
    tr = tr[0].numpy()  # T,N,2
    res = {}
    for i, f in enumerate(fr):
        g = []
        for j, p in enumerate((a, b)):
            pts = tr[i, j * 5:(j + 1) * 5]
            c = [(pts[k, 0] / SW - OFFS[k][0] * p[3], pts[k, 1] / SH - OFFS[k][1] * p[4]) for k in range(5)]
            g.append((float(np.median([x[0] for x in c])), float(np.median([x[1] for x in c]))))
        res[f] = fuse(g[0], g[1], fa, fb, f)
        DIS[f] = (((g[0][0] - g[1][0]) * aspect) ** 2 + (g[0][1] - g[1][1]) ** 2) ** .5   # forward vs backward disagreement
    return res
rows = []
for kind in parts.split(','):
    if kind not in pins: continue
    for n in [int(x) for x in configs.split(',')]:
        if n > len(pins[kind]) - 1: continue
        kept, hidden = split(pins[kind], n)
        t0 = time.time(); sc = {'interp': 0, 'cotracker': 0}; m = 0; frames_run = 0
        for a, b, hs in stretches(kept, hidden, max_n):
            import resource; res = run_stretch(a, b); print('stretch', a[0], b[0], 'rss GB', resource.getrusage(resource.RUSAGE_SELF).ru_maxrss/1e6, flush=True); frames_run += (b[0] - a[0]) // stride
            for t in hs:
                near = min(res, key=lambda f: abs(f - t[0]))
                sc['interp'] += hit(interp(kept, t[0]), t, aspect); sc['cotracker'] += hit(res[near], t, aspect); m += 1; PINLOG.append(dict(part=kind, kept=len(kept), err=(((res[near][0] - t[1]) * aspect) ** 2 + (res[near][1] - t[2]) ** 2) ** .5 / max(t[3] * aspect, t[4]), dis=DIS[near], size=max(t[3] * aspect, t[4])))
        if m:
            rows.append(dict(part=kind, kept=len(kept), scored=m, secs=round(time.time() - t0), frames_run=frames_run, **{k: v / m for k, v in sc.items()}))
            print(rows[-1], flush=True); json.dump(rows, open(out_path, 'w'), indent=1); json.dump(PINLOG, open(out_path + '.pins', 'w'))
