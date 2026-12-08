import json,glob,os,sys,numpy as np
from scipy.signal import find_peaks
from scipy.ndimage import median_filter,uniform_filter1d
man={m['id']:m for f in glob.glob(sys.argv[1]+'/manifest_*.json') for m in json.load(open(f))}
POS=['hand_any','handL','handR','nose','hips','wristL','wristR']; VEL=['flow_y','flow_c']
def prep(x):
  ok=~np.isnan(x)
  if ok.mean()<.5: return None,ok.mean()
  i=np.arange(len(x)); x=np.interp(i,i[ok],x[ok])
  x=x-median_filter(x,31,mode='nearest'); x=uniform_filter1d(x,3)
  s=x.std(); return (x/s if s>0 else None),ok.mean()
def turns(x,prom):
  p,_=find_peaks(x,prominence=prom); q,_=find_peaks(-x,prominence=prom); return np.sort(np.r_[p,q])
def f1(a,b,tol=2):
  if len(a)==0 or len(b)==0: return 0.
  hit=lambda u,v: np.mean([np.min(np.abs(v-k))<=tol for k in u])
  p,r=hit(b,a),hit(a,b); return 2*p*r/(p+r) if p+r else 0.
def score(s,x):
  best=0
  for L in range(-7,8):
    a=s[max(0,L):len(s)+min(0,L)]; b=x[max(0,-L):len(x)-max(0,L)]
    c=np.corrcoef(a,b)[0,1]
    if abs(c)>abs(best): best=c
  return best, f1(turns(s,.5),turns(x,.5))
rows=[]
for f in sorted(glob.glob('sig/*.npz')):
  cid=os.path.basename(f)[:-4]; m=man[cid]; d=np.load(f); n=len(d['flow_y'])
  ax=m['axes'].get('main') or next(iter(m['axes'].values()))
  t=np.array([a for a,_ in ax]); p=np.array([b for _,b in ax],float)
  s=np.interp(np.arange(n)*1000/15,t,p); s=s-median_filter(s,31,mode='nearest'); s=s/(s.std() or 1)
  if s.std()==0: continue
  row={'id':cid,'tech':m['tech'],'stem':m['stem'][:40]}
  sig={k:d[k] for k in POS}; sig.update({k:np.cumsum(d[k]) for k in VEL})
  for k,v in sig.items():
    x,cov=prep(v.copy())
    if x is None: row[k]=(np.nan,np.nan,cov); continue
    r,F=score(s,x); rn,Fn=score(s,np.roll(x,300))
    row[k]=(abs(r),F,cov,abs(rn),Fn,np.sign(r))
  rows.append(row)
json.dump(rows,open('scores.json','w'),default=float)
ks=POS+VEL
print(f"{'signal':9} {'n':>3} {'cov':>5} {'corr':>5} {'null':>5} {'F1':>5} {'nullF1':>6} {'win%':>5}")
for k in ks:
  v=[r[k] for r in rows if not np.isnan(r[k][0])]
  if not v: continue
  a=np.array([x for x in v])
  print(f"{k:9} {len(v):3d} {np.mean([r[k][2] for r in rows]):5.2f} {a[:,0].mean():5.2f} {a[:,3].mean():5.2f} {a[:,1].mean():5.2f} {a[:,4].mean():6.2f} {100*np.mean(a[:,0]>=.5):5.0f}")
b=[max((r[k][0] for k in ks if not np.isnan(r[k][0])),default=np.nan) for r in rows]
print('best-signal-per-clip corr',round(np.nanmean(b),2),'clips>=.5',np.mean(np.array(b)>=.5))
