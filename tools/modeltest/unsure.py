"""Does forward-vs-backward disagreement tell wrong guesses from right ones? AUC per part (0.5 = chance),
and: if we ask for the k most-disagreeing hidden pins, what share of the bad ones do they catch.
usage: unsure.py res.json.pins"""
import sys, json, numpy as np, collections
d = json.load(open(sys.argv[1])); by = collections.defaultdict(list)
for r in d: by[(r['part'], r['kept'])].append(r)
def auc(pos, neg):
    if not pos or not neg: return float('nan')
    return float(np.mean([(p > n) + .5 * (p == n) for p in pos for n in neg]))
for (part, kept), rs in sorted(by.items()):
    bad = [r for r in rs if r['err'] > .25]; good = [r for r in rs if r['err'] <= .25]
    rs2 = sorted(rs, key=lambda r: -r['dis'] / r['size']); k = max(1, len(bad))
    caught = sum(r['err'] > .25 for r in rs2[:k])
    print(f"{part:6} kept {kept:3} n {len(rs):3} bad {len(bad):3}  AUC {auc([r['dis']/r['size'] for r in bad], [r['dis']/r['size'] for r in good]):.2f}  top-{k} flagged hits {caught}/{k}")
