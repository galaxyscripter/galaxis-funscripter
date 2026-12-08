import json,numpy as np,sys
G=30
def load(v,sids):
    d=json.load(open(f'{v}.json')); A=d['w']/d['h']; P={}; frames=set()
    for s in d['sections']:
        if s['id'] in sids:
            for p in s['pins']:
                frames.add(p['frame'])
                for q in p['parts']:
                    if q['gone']: continue
                    x,y,w,h=q['rect']; P.setdefault(q['kind'],{})[p['frame']]=(x+w/2,y+h/2,w,h)
    return P,A,sorted(frames),d
def series(pins,frames,G=G):
    """linear interp of a kind's pins on frames; NaN if the gap around f > G"""
    fr=np.array(sorted(pins)); xy=np.array([pins[f][:2] for f in fr]); out=np.full((len(frames),2),np.nan)
    for i,f in enumerate(frames):
        j=np.searchsorted(fr,f)
        if j<len(fr) and fr[j]==f: out[i]=xy[j]; continue
        if 0<j<len(fr) and fr[j]-fr[j-1]<=G:
            w=(f-fr[j-1])/(fr[j]-fr[j-1]); out[i]=(1-w)*xy[j-1]+w*xy[j]
    return out
if __name__=='__main__':
    for v,s in [('v1',[15]),('v2',[4,9])]:
        P,A,fr,d=load(v,s); T=series(P['tip'],fr); B=series(P['base'],fr)
        ok=~np.isnan(T[:,0])&~np.isnan(B[:,0]); print(v,len(fr),{k:len(x) for k,x in P.items()},'both',ok.sum())
        idx=np.where(ok)[0]; segs=np.split(idx,np.where(np.diff([fr[i] for i in idx])>G)[0]+1); print([len(x) for x in segs][:40])
