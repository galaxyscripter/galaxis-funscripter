"""Base + shaft-angle tracking from body cues, scored against Tim's pins.
usage: angle_eval.py tracking.json pose.json out.json sid...
Pins: tip/base boxes. Pose: DWPose 133 kps per person per pinned frame (x, y normalised, score).
Base cues: hips / knees / belly (hip-shoulder blend) of the nearest person + offset learned at kept pins.
Angle cues: body axis (torso, thighs) + offset learned at kept pins; contacts (hands, mouth) on the shaft line.
Tip = predicted base + interpolated length along predicted angle. All guesses fall back to a straight line."""
import sys, json, numpy as np
pj, posej, out = sys.argv[1:4]; sids = set(map(int, sys.argv[4:]))
d = json.load(open(pj)); A = d['w'] / d['h']; pose = {int(k): np.array(v) if v else np.zeros((0, 133, 3)) for k, v in json.load(open(posej)).items()}
C = 0.3  # keypoint score needed
def load(sec):
  pins = {}
  for p in sec['pins']:
    for q in p['parts']:
        if q['gone'] or q['kind'] not in ('base', 'tip'): continue
        x, y, w, h = q['rect']; pins.setdefault(q['kind'], {})[p['frame']] = (np.array([(x + w / 2) * A, y + h / 2]), max(w * A, h))
  return pins
def P(kp, idx):  # mean of confident keypoints, aspect space
    g = [i for i in idx if kp[i, 2] > C]
    return np.array([kp[g, 0].mean() * A, kp[g, 1].mean()]) if g else None
def anchors(kp):
    hip = P(kp, [11, 12]); sh = P(kp, [5, 6]); kn = P(kp, [13, 14])
    r = {'hips': hip, 'knees': kn, 'belly': (0.7 * hip + 0.3 * sh) if hip is not None and sh is not None else None}
    r['torso'] = np.arctan2(*(sh - hip)[::-1]) if hip is not None and sh is not None else None
    r['thighs'] = np.arctan2(*(kn - hip)[::-1]) if hip is not None and kn is not None else None
    fc = kp[23:91][kp[23:91, 2] > C]
    r['head'] = np.log([max(np.ptp(fc[:, 0]) * A, np.ptp(fc[:, 1]))]) if len(fc) > 10 else None
    r['torso_len'] = np.log([np.linalg.norm(sh - hip)]) if hip is not None and sh is not None else None
    r['contacts'] = [c for c in (P(kp, range(91, 112)), P(kp, range(112, 133)), P(kp, range(71, 91))) if c is not None]
    return r
AN = {f: [anchors(kp) for kp in v] for f, v in pose.items()}
def split(fr, n):
    n = min(n, len(fr)); idx = set(np.linspace(0, len(fr) - 1, n).round().astype(int).tolist())
    return [f for i, f in enumerate(fr) if i in idx], [f for i, f in enumerate(fr) if i not in idx]
def lerp(frs, vals, f):
    return np.array([np.interp(f, frs, [v[i] for v in vals]) for i in range(len(vals[0]))])
def alerp(frs, angs, f):  # circular interpolation
    u = np.unwrap(angs); return float(np.interp(f, frs, u))
wrap = lambda a: (a + np.pi) % (2 * np.pi) - np.pi
def rel(kf, truth, cue, f, near):
    """cue(frame) -> list of candidate values; learn truth - cue at kept frames (candidate nearest truth), interpolate, apply at f
    choosing the candidate whose prediction is nearest the line guess `near`. Angles if truth is float."""
    ang = isinstance(truth[kf[0]], float)
    fs, offs = [], []
    for k in kf:
        cs = cue(k)
        if not cs: continue
        dist = (lambda c: abs(wrap(truth[k] - c))) if ang else (lambda c: np.linalg.norm(truth[k] - c))
        c = min(cs, key=dist)
        if dist(c) > (0.6 if ang else 0.25): continue
        fs.append(k); offs.append(wrap(truth[k] - c) if ang else truth[k] - c)
    cs = cue(f)
    if len(fs) < 2 or not cs: return None
    o = alerp(fs, offs, f) if ang else lerp(fs, offs, f)
    preds = [c + o for c in cs]
    if ang:
        p = min(preds, key=lambda p: abs(wrap(p - near)));  return wrap(p) if abs(wrap(p - near)) < 0.8 else None
    p = min(preds, key=lambda p: np.linalg.norm(p - near)); return p if np.linalg.norm(p - near) < 0.3 else None
def run(pins, n, acc):
    B, T = pins['base'], pins['tip']
    both = sorted(set(B) & set(T))
    kb, hb = split(sorted(B), n); kt, ht = split(sorted(T), n)
    bl = lambda f: lerp(kb, [B[k][0] for k in kb], f); tl = lambda f: lerp(kt, [T[k][0] for k in kt], f)
    btruth = {k: B[k][0] for k in kb}
    # angle truth at kept tip frames (base from kept base or line)
    at = {k: float(np.arctan2(*(T[k][0] - (B[k][0] if k in btruth else bl(k)))[::-1])) for k in kt}
    L = {k: float(np.linalg.norm(T[k][0] - (B[k][0] if k in btruth else bl(k)))) for k in kt}
    def base(f, how):
        g = bl(f)
        if how == 'line': return g
        if f in btruth: return btruth[f]
        ps = [p for a in how.split('+') for p in [rel(kb, btruth, lambda k, a=a: [x[a] for x in AN.get(k, []) if x[a] is not None], f, g)] if p is not None]
        return np.mean(ps, 0) if ps else g
    def angle(f, b, how):
        g = float(np.arctan2(*(tl(f) - bl(f))[::-1]))
        if how == 'line': return g
        ps = []
        for a in how.split('+'):
            if a in ('torso', 'thighs'):
                p = rel(kt, at, lambda k, a=a: [x[a] for x in AN.get(k, []) if x[a] is not None], f, g)
            else:  # contacts: hand/mouth lying near the guessed shaft line, beyond 30% of its length
                Lf = alerp(sorted(L), [L[k] for k in sorted(L)], f); cs = []
                for x in AN.get(f, []):
                    for c in x['contacts']:
                        v = c - b; r = np.linalg.norm(v); th = float(np.arctan2(v[1], v[0]))
                        if 0.3 * Lf < r < 1.4 * Lf and abs(wrap(th - g)) < 0.6: cs.append((r, th))
                p = max(cs)[1] if cs else None
            if p is not None: ps.append(p)
        return float(np.arctan2(np.mean(np.sin(ps)), np.mean(np.cos(ps)))) if ps else g
    LL = {k: np.log([v]) for k, v in L.items()}
    def reach(k):  # distance base -> contacts lying on the shaft line (line base, line angle)
        b = btruth.get(k, bl(k)); g = float(np.arctan2(*(tl(k) - bl(k))[::-1])); out = []
        for x in AN.get(k, []):
            for c in x['contacts']:
                v = c - b; th = float(np.arctan2(v[1], v[0]))
                if abs(wrap(th - g)) < 0.5 and np.linalg.norm(v) > 1e-3: out.append(np.log([np.linalg.norm(v)]))
        return out
    def tip(f, b, th, lh='line'):
        Lf = alerp(sorted(L), [L[k] for k in sorted(L)], f)
        if lh == 'reach':
            p = rel(sorted(LL), LL, reach, f, np.log([Lf]))
            if p is not None: Lf = float(np.exp(p[0]))
        elif lh != 'line':
            p = rel(sorted(LL), LL, lambda k: [x[lh] for x in AN.get(k, []) if x[lh] is not None], f, np.log([Lf]))
            if p is not None: Lf = float(np.exp(p[0]))
        return b + Lf * np.array([np.cos(th), np.sin(th)])
    hit = lambda p, t: np.linalg.norm(p - t[0]) / t[1] <= 0.25
    for bh in ('line', 'hips', 'belly', 'knees', 'hips+belly+knees'):
        acc[('base', bh)] += [hit(base(f, bh), B[f]) for f in hb]
        for ah in ('line', 'torso', 'thighs', 'contacts', 'torso+thighs', 'contacts+torso+thighs'):
            hidden = [f for f in both if not (f in kb and f in kt)]
            errs = [abs(wrap(angle(f, base(f, bh), ah) - float(np.arctan2(*(T[f][0] - B[f][0])[::-1])))) * 180 / np.pi for f in hidden]
            if bh == 'line': acc[('angle', ah)] += errs
            acc[('tip', bh, ah)] += [hit(tip(f, base(f, bh), angle(f, base(f, bh), ah)), T[f]) for f in ht]
    for lh in ('head', 'torso_len', 'reach'):
        acc[('tip', 'line', 'contacts', 'len ' + lh)] += [hit(tip(f, bl(f), angle(f, bl(f), 'contacts'), lh), T[f]) for f in ht]
        acc[('tip*', 'true base + true angle', 'len ' + lh)] += [hit(tip(f, B[f][0], float(np.arctan2(*(T[f][0] - B[f][0])[::-1])), lh), T[f]) for f in ht if f in B]
    acc[('tip', 'straight line')] += [hit(tl(f), T[f]) for f in ht]
    tb = lambda f: float(np.arctan2(*(T[f][0] - B[f][0])[::-1]))
    hb2 = [f for f in ht if f in B]  # oracle splits: where does tip error come from?
    acc[('tip*', 'true base + line angle')] += [hit(tip(f, B[f][0], angle(f, B[f][0], 'line')), T[f]) for f in hb2]
    acc[('tip*', 'line base + true angle')] += [hit(tip(f, bl(f), tb(f)), T[f]) for f in hb2]
    acc[('tip*', 'true base + true angle')] += [hit(tip(f, B[f][0], tb(f)), T[f]) for f in hb2]
from collections import defaultdict
secs = {s['id']: load(s) for s in d['sections'] if s['id'] in sids}
tot = sum(min(len(p['base']), len(p['tip'])) for p in secs.values())
res = {}
for n in (10, 25, 50, 100):
    if n > tot: continue
    acc = defaultdict(list)
    for p in secs.values(): run(p, max(2, round(n * min(len(p['base']), len(p['tip'])) / tot)), acc)
    for k, v in acc.items():
        v = np.array(v, float)
        res.setdefault(' / '.join(k), {})[n] = ([round(float(np.mean(v <= 15) * 100)), round(float(np.median(v)), 1)] if k[0] == 'angle' else round(float(v.mean() * 100))) if len(v) else None
        res[' / '.join(k)]['n%d' % n] = len(v)
json.dump(res, open(out, 'w'), indent=0)
for k, v in res.items(): print(f"{k:42}", '  '.join(f"{n}:{v[n]}(n{v['n%d' % n]})" for n in (10, 25, 50, 100) if n in v))
