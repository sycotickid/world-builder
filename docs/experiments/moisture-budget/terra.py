from model import *
import json
kv=json.load(open(R+'tmp/final.json')); w=World('terraforge'); M=Model(w); P=M.run(**kv); P.astype('<f4').tofile(R+'tmp/rain_terraforge.f32')
e=np.fromfile(R+'runs/base/terraforge/elev.f32','<f4'); 
from budget import regions
G=regions(w.fp,w.fa,e,False); L=e>=0
for lab,x in(('master',np.fromfile(R+'runs/base/terraforge/p12.f32','<f4').reshape(-1,12)),('A',np.fromfile(R+'runs/A/terraforge/p12.f32','<f4').reshape(-1,12)),('prototype',P)):
    A=x.sum(1); T=w.tsurf.mean(1); print(f'{lab:10} global {np.average(A,weights=w.fa):.0f}',{n:round(float(np.average(A[q],weights=w.fa[q]))) for n,q in G.items()},'dry<250&T>5 %.1f%%'%(100*w.fa[L&(A<250)&(T>5)].sum()/w.fa[L].sum()))
print('W mean',np.average(M.W.mean(1),weights=w.area),'closure %',100*np.sum((M.B[:,0]+M.B[:,1]+M.B[:,2]-M.B[:,3])*w.area)/np.sum(M.B[:,3]*w.area))
