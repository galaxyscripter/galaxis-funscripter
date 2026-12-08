import json,numpy as np
from ev import load,series
rng=np.random.default_rng(1)
def dist(a,b,A): d=(a-b)*np.array([A,1]); return np.hypot(d[:,0],d[:,1])
def kept_interp(pins,frames,n):
    fr=sorted(pins); idx=np.linspace(0,len(fr)-1,min(n,len(fr))).round().astype(int); kp={fr[i]:pins[fr[i]] for i in sorted(set(idx))}
    return series(kp,frames,G=10**6)
def stretches(frames,idx,gap=60,minn=3):
    out=[];cur=[idx[0]]
    for a,b in zip(idx,idx[1:]):
        if frames[b]-frames[a]<=gap: cur.append(b)
        else: out.append(cur);cur=[b]
    out.append(cur); return [s for s in out if len(s)>=minn]
def zs(x): return (x-np.nanmean(x))/(np.nanstd(x)+1e-9)
def score(S,L,frames,segs):
    """S,L arrays on frames. raw pooled r, within-stretch r (n-weighted), direction agreement, shape MAE (min-max per stretch)"""
    ok=~np.isnan(S)&~np.isnan(L); raw=np.corrcoef(S[ok],L[ok])[0,1] if ok.sum()>5 else np.nan
    sp=float(np.corrcoef(np.argsort(np.argsort(S[ok])),np.argsort(np.argsort(L[ok])))[0,1]) if ok.sum()>5 else np.nan
    mm0=lambda x:(x-np.nanmin(x))/(np.nanmax(x)-np.nanmin(x)); pe=float(np.nanmedian(np.abs(mm0(S[ok])-mm0(L[ok])))) if ok.sum()>5 else np.nan; nn=int(ok.sum())
    rs=[];ws=[];da=[];dn=0;mae=[];
    for s in segs:
        s=[i for i in s if ok[i]]
        if len(s)<3: continue
        a,b=S[s],L[s]
        if a.std()<1e-6 or b.std()<1e-6: continue
        rs.append(np.corrcoef(a,b)[0,1]); ws.append(len(s))
        dS=np.diff(a);dL=np.diff(b);m=np.abs(dL)>0.15*b.std(); da+=list(np.sign(dS[m])==np.sign(dL[m]))
        mm=lambda x:(x-x.min())/(x.max()-x.min()); mae.append(np.abs(mm(a)-mm(b)).mean())
    w=np.array(ws); return dict(raw=raw,sp=sp,pe=pe,N=nn,within=float(np.average(rs,weights=w)) if rs else np.nan,dir=float(np.mean(da)) if da else np.nan,mae=float(np.mean(mae)) if mae else np.nan,n=int(w.sum()),
        pos=float(np.mean(np.array(rs)>0.5)) if rs else np.nan)
def pca_proj(c,segs):
    out=np.full(len(c),np.nan)
    for s in segs:
        p=c[s]; 
        if np.isnan(p).any(): continue
        u,sv,vt=np.linalg.svd(p-p.mean(0),full_matrices=False); ax=vt[0]
        if ax[1]>0: ax=-ax   # up on screen = increasing (base assumed lower)
        out[s]=(p-p.mean(0))@ax
    return out
R={}
for v,s in [('v1',[15]),('v2',[4,9])]:
    P,A,fr,d=load(v,s); fr=np.array(fr); mp=json.load(open(f'mp_{v}.json')); mp={int(k):x for k,x in mp.items()}
    tipf=sorted(P['tip']); idx=[i for i,f in enumerate(fr) if f in P['tip']]
    Tt=np.array([P['tip'][f][:2] for f in fr[idx]]); T=np.full((len(fr),2),np.nan); T[idx]=Tt
    Btrue=series(P['base'],fr,G=150)  # base, interp over up to 5 s
    okb=~np.isnan(Btrue[:,0]); segs=stretches(fr,[i for i in idx if okb[i]]); allidx=[i for i in idx if okb[i]]
    L=dist(T,Btrue,A)
    cont={'left':series(P['left'],fr,60) if 'left' in P else None,'right':series(P['right'],fr,60) if 'right' in P else None,'head':series(P['head'],fr,60) if 'head' in P else None}
    # mouth proxy: head centre moved down by 0.25 head height
    if cont['head'] is not None:
        hh=series({f:(x,y+0.25*h,w,h) for f,(x,y,w,h) in P['head'].items()},fr,60); cont['mouth']=hh
    # mediapipe hands: the detected hand nearest to Tim's pin of that hand (oracle pick) 
    def mph(kind):
        out=np.full((len(fr),2),np.nan)
        for i,f in enumerate(fr):
            if np.isnan(cont[kind][i,0]) or not mp[f]: continue
            cs=np.array([np.mean(h,axis=0) for h in mp[f]]); dd=dist(cs,cont[kind][i],A); j=dd.argmin()
            if dd[j]<0.12*A*0+0.25: out[i]=cs[j]
        return out
    def mpb():
        out=np.full((len(fr),2),np.nan)
        for i,f in enumerate(fr):
            if np.isnan(Btrue[i,0]) or not mp[f]: continue
            cs=np.array([np.mean(h,axis=0) for h in mp[f]]); dd=dist(cs,Btrue[i],A); out[i]=cs[dd.argmin()]
        return out
    cont['mp_nearest_base']=mpb()
    for k in ('left','right'):
        if cont[k] is not None: cont['mp_'+k]=mph(k)
    res={}
    nseg=len(allidx); res['_info']=dict(tip_pins=len(idx),eval_frames=nseg,stretches=len(segs))
    def Lsig(c,B): return dist(c,B,A)
    for name,c in cont.items():
        if c is None or np.isnan(c[:,0]).all(): continue
        res[f'dist-to-true-base | {name}']=score(Lsig(c,Btrue),L,fr,segs)
    # nearest contact (pins) to base, and mean
    for tag,names in (('hands+mouth',['left','right','mouth']),):
        D=np.vstack([Lsig(cont[n],Btrue) for n in names if cont.get(n) is not None]); 
        with np.errstate(all='ignore'): res[f'dist-to-true-base | nearest of {tag}']=score(np.nanmin(D,0),L,fr,segs); res[f'dist-to-true-base | mean of {tag}']=score(np.nanmean(D,0),L,fr,segs)
    best=max([n for n in cont if cont[n] is not None and n!='head' and not n.startswith('mp_')],key=lambda n:np.sum(~np.isnan(cont[n][:,0])))
    c=cont[best]
    # base noise sweep for the best contact
    sd=[('true',Btrue)]
    for n in (10,25,50):
        sd.append((f'line from {n} kept base pins',kept_interp(P['base'],fr,n)))
    for sg in (0.01,0.02,0.04,0.08):
        sd.append((f'true + noise {sg}H',Btrue+rng.normal(0,sg,Btrue.shape)))
    stat=np.tile(np.nanmedian(Btrue,0),(len(fr),1)); sd.append(('static base (no tracking)',stat))
    for nm,B in sd: res[f'BASE SWEEP ({best}) | {nm}']=score(Lsig(c,B),L,fr,segs)
    # contact (PCA) proxy, hands & mouth
    for n in ('left','right','mouth','mp_nearest_base'):
        if cont.get(n) is not None: res[f'contact method (PCA axis) | {n}']=score(pca_proj(cont[n],segs),L,fr,segs)
    for n in ():
        if n in cont: res[f'contact method (PCA axis) | {n}']=score(pca_proj(cont[n],segs),L,fr,segs)
    # shaft line baseline: tip and base both from kept pins
    for n in (25,50):
        Tl=kept_interp(P['tip'],fr,n); Bl=kept_interp(P['base'],fr,n)
        # tip frames not kept are hidden
        kt=set(sorted(P['tip'])[i] for i in np.linspace(0,len(P['tip'])-1,n).round().astype(int))
        S=Lsig(Tl,Bl); S[[i for i,f in enumerate(fr) if f in kt]]=np.nan
        res[f'shaft line baseline | {n} kept tip+base']=score(S,L,fr,segs)
    R[v]=res
json.dump(R,open('results.json','w'),indent=1,default=float)
for v,res in R.items():
    print('==',v,res['_info'])
    for k,x in res.items():
        if k!='_info': print(f"{k:62s} N {x['N']:3d} sp {x['sp']:+.2f} pe {x['pe']:.2f} raw {x['raw']:+.2f}  within {x['within']:+.2f}  r>.5 {x['pos']*100:3.0f}%  dir {x['dir']*100:3.0f}%  mae {x['mae']:.2f}  n {x['n']}")
