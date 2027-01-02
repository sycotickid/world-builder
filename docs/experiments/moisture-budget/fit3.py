from ev import *
import cma
w=World('earth'); M_=Model(w)
HOLD=AC['Africa']|AC['Australia']
bx=((la+90)//10).astype(int).clip(0,17)*18+((lo+180)//20).astype(int).clip(0,17); b5=((la+90)//5).astype(int).clip(0,35)*72+((lo+180)//5).astype(int).clip(0,71); key=np.where(L,b5,bx+4000)
ok=(~HOLD)&(la>-60); u,inv=np.unique(key[ok],return_inverse=True); wa=np.bincount(inv,a[ok]); isl=u<4000; W8=wa.copy(); W8[isl]*=.5/wa[isl].sum(); W8[~isl]*=.5/wa[~isl].sum()
box=lambda X:np.stack([np.bincount(inv,a[ok]*X[ok,m])/wa for m in range(12)],1)
Ob=np.sqrt(box(OP)); Vb=np.bincount(inv,a[ok]*OV[ok])/wa
def J(P,WW):
    d=((np.sqrt(box(P))-Ob)**2).mean(1); rain=np.sqrt((W8*d).sum()); v=np.bincount(inv,a[ok]*(w.up@WW.mean(1))[ok])/wa; wat=np.sqrt((W8*(np.log(v/Vb))**2).sum()); 
    A_,O_=np.sqrt(P.sum(1)),np.sqrt(OP.sum(1)); z=0; c=0
    for q_ in (ok&L,ok&~L):  # contrast: spread of sqrt(rain) must match; zonal means of the training area
        sd=lambda x:np.sqrt(np.average((x-np.average(x,weights=a[q_]))**2,weights=a[q_])); c+=abs(sd(A_[q_])/sd(O_[q_])-1)/2
        bb_=((la[q_]+90)//10).astype(int); m_=lambda x:np.bincount(bb_,a[q_]*x[q_],18); w_=np.bincount(bb_,a[q_],18); g_=w_>0; z+=np.sqrt(np.sum((m_(P.sum(1))-m_(OP.sum(1)))[g_]**2/w_[g_])/w_.sum())/2
    return rain+wat+c+z/150,rain,wat,c,z
if __name__=='__main__':
    for n in('master','k_new'):
        pp=np.fromfile(R+('runs/base/earth' if n=='master' else 'runs/A/earth')+'/p12.f32','<f4').reshape(-1,12); print(n,'rain error',J(pp,np.ones((w.n,12)))[1])
    SP=eval('dict(%s)'%sys.argv[1]); FX=eval('dict(%s)'%sys.argv[2]); out=sys.argv[3]; N=int(sys.argv[4]); ks=list(SP); lo_=np.array([SP[k][1] for k in ks]); hi_=np.array([SP[k][2] for k in ks]); x0=(np.array([SP[k][0] for k in ks])-lo_)/(hi_-lo_)
    es_=cma.CMAEvolutionStrategy(x0,.2,dict(bounds=[0,1],popsize=8,seed=3,verbose=-9)); best=9; bP=np.fromfile(R+'runs/A/earth/p12.f32','<f4').reshape(-1,12); t=time.time()
    for g in range(N):
        X=es_.ask(); Fv=[]
        for x in X:
            kv={**dict(zip(ks,(lo_+x*(hi_-lo_)).tolist())),**FX}; M_.add=M_.gill(bP,kv['gq'],60.,2.5,.7); P=M_.run(**{**kv,'gq':0.}); M_.add=None; j=J(P,M_.W); Fv.append(j[0] if np.isfinite(j[0]) else 99)
            if Fv[-1]<best: best=Fv[-1]; json.dump(kv,open(out,'w')); bP=P; 
        es_.tell(X,Fv); print(g,round(best,4),round(float(np.median(Fv)),4),f'{time.time()-t:.0f}s',{k:float('%.3g'%v) for k,v in json.load(open(out)).items()},flush=True)
