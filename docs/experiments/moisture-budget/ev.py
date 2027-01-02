import sys; sys.argv=[sys.argv[0]]+sys.argv[1:]
from crit import *
from model import *
OV=np.nan_to_num(np.fromfile(R+'data/obs_v.f32','<f4').astype(float)); OP=np.fromfile(R+'runs/base/observed/p12.f32','<f4').reshape(-1,12)
AC=dict(G)
AC['Africa']=L&(la>-35)&(la<36)&(lo>-18)&(lo<51)&~((lo>35)&(la>13)&(lo>43)); AC['Australia']=L&(la>-44)&(la<-10)&(lo>112)&(lo<154)
import os,metrics
_D=R+'tmp/lat'; os.makedirs(_D,exist_ok=True); _S=R+'runs/A/earth'
for _f in('points.f64','elev.f32','ice.f32','biome.u8'):
    if not os.path.lexists(f'{_D}/{_f}'): os.symlink(f'{_S}/{_f}',f'{_D}/{_f}')
_ai=np.fromfile(_S+'/ai.f32','<f4'); _pA=np.fromfile(_S+'/p12.f32','<f4').reshape(-1,12).sum(1)
def lat_share(P):
    (_ai*P.sum(1)/np.maximum(_pA,1e-3)).astype('<f4').tofile(_D+'/ai.f32'); P.astype('<f4').tofile(_D+'/p12.f32'); return metrics.analyse(_D)
def full(M_,P):
    r=crit(P); W=M_.w.up@(M_.W.mean(1)); T=np.abs(la)<20; av=lambda q,x:np.average(x[q],weights=a[q])
    r['W']=av(a>0,W)/av(a>0,OV); r['WT']=av(T,W)/av(T,OV); r['WTl']=av(T&L,W)/av(T&L,OV); r['mc']=np.mean([r['corr'][k]-MC[k] for k in MC]); A=P.sum(1); O=OP.sum(1); r['regs']={k:(av(AC[k],A),av(AC[k],O)) for k in AC}
    se=~L; 
    q=lat_share(P); r['lat']=q['zonal_share_ai']; r['ew']=q['east_west_ratio']; r['clos']=np.sum((M_.B[:,0]+M_.B[:,1]+M_.B[:,2]-M_.B[:,3])*M_.w.area)/np.sum(M_.B[:,3]*M_.w.area); return r

def line(n,r):
    g=r['regs']; print(f"{n} | Pall {r['Pall']:.0f} land {r['Pland']:.0f} gP {r['gP']:.0f} lP {r['lP']:.0f} | W {r['W']:.2f} trop {r['WT']:.2f} tl {r['WTl']:.2f} | BWh {r['BWh']:.1f} | Congo {r['Congo']:.0f} Amz {r['Amazon']:.0f} int {r['tropical >800km']:.0f} | lat {r['lat']:.3f} ew {r['ew']:.2f} | corr mean {r['mc']:+.3f} worst {min((v-MC[k],k) for k,v in r['corr'].items())} | close {100*r['clos']:+.2f}%",flush=True)
def bandt(P,M_):
    W=M_.w.up@M_.W.mean(1); A=P.sum(1); O=OP.sum(1); sea=~L; f=lambda m,x:np.average(x[m],weights=a[m]) if m.sum() else 0
    print('lat  P sea(obs) land(obs)  W sea(obs) land(obs)')
    for b in range(-60,70,10):
        q=(la>=b)&(la<b+10); print(f'{b:4} {f(q&sea,A):6.0f}({f(q&sea,O):5.0f}) {f(q&L,A):6.0f}({f(q&L,O):5.0f})   {f(q&sea,W):5.1f}({f(q&sea,OV):5.1f}) {f(q&L,W):5.1f}({f(q&L,OV):5.1f})')
