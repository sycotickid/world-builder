import os; os.environ["OPENBLAS_NUM_THREADS"]="1"
import sys; sys.path.insert(0,'/path/to/scratch/py')
import numpy as np, scipy.sparse as sp, scipy.sparse.linalg as sl
from scipy.spatial import ConvexHull, cKDTree
R='/path/to/scratch/'; DAY=86400.; SM=DAY  # mm = kg/m2
es=lambda t:6.112*np.exp(17.62*t/(243.12+t))
def _wsat_table(g=9.81):  # parcels at 80 % humidity: dry adiabat to cloud base
    # saturated column (mm) over a surface at temperature T: moist adiabat, never steeper than the 6.5 K/km standard atmosphere
    Ts=np.arange(-80.,61.); out=[]
    for T0 in Ts:
        T=T0+273.15; p=1e5; W=0; qs=.8*.622*es(T0)/(1000-.378*es(T0)); cloud=False; dp=500.; L=2.5e6; cp=1004.; Rd=287.; Rv=461.5
        while p>1.5e4:
            e=min(es(T-273.15)*100,.5*p); q=.622*e/(p-.378*e); W+=q*dp/g
            G=g*(1+L*q/(Rd*T))/(cp+L*L*q/(Rv*T*T)); cloud=cloud or q<=qs; G=min(G,6.5e-3) if cloud else g/cp; dz=Rd*T*(1+.61*q)/(p*g)*dp; T-=G*dz; T=max(T,195.); p-=dp
        out.append(W)
    return Ts,np.array(out)
TT,WW=_wsat_table(); wsat=lambda t:np.interp(t,TT,WW)
class World:
    def __init__(s,name):
        d=R+f'in/{name}/'; f=lambda n:np.fromfile(d+n+'.f32','<f4').astype(float)
        s.a,s.om,s.rho,s.lapse=f('meta'); P=f('cpoints').reshape(-1,3); P/=np.linalg.norm(P,axis=1)[:,None]; n=s.n=len(P); s.p=P
        F=np.fromfile(R+('runs/base/earth/' if name=='earth' else f'runs/base/{name}/')+'points.f64','<f8').reshape(-1,3); s.fp=F; s.fa=np.fromfile(R+f'runs/base/{name}/area.f64','<f8')
        h=ConvexHull(P).simplices; A,B,C=P[h[:,0]],P[h[:,1]],P[h[:,2]]; cc=np.cross(B-A,C-A); cc/=np.linalg.norm(cc,axis=1)[:,None]; cc*=np.sign((cc*A).sum(1))[:,None]
        ed={}
        for k,t in enumerate(h):
            for i,j in((t[0],t[1]),(t[1],t[2]),(t[0],t[2])): ed.setdefault((min(i,j),max(i,j)),[]).append(k)
        E=np.array(list(ed)); K=np.array(list(ed.values())); s.i,s.j=E.T
        s.ln=s.a*2*np.arcsin(np.linalg.norm(cc[K[:,0]]-cc[K[:,1]],axis=1)/2); s.d=s.a*2*np.arcsin(np.linalg.norm(P[s.i]-P[s.j],axis=1)/2)
        m=P[s.i]+P[s.j]; m/=np.linalg.norm(m,axis=1)[:,None]; t=P[s.j]-P[s.i]; t-=m*(t*m).sum(1)[:,None]; s.nrm=t/np.linalg.norm(t,axis=1)[:,None]; s.m=m
        ar=np.zeros(n)
        q=s.ln*s.d/4; np.add.at(ar,s.i,q); np.add.at(ar,s.j,q); s.area=ar
        s.lat=np.degrees(np.arcsin(P[:,2])); s.lon=np.degrees(np.arctan2(P[:,1],P[:,0])); s.flat=np.degrees(np.arcsin(F[:,2]))
        # fine<->coarse
        s.own=cKDTree(P).query(F)[1]; w=s.fa; s.fw=np.bincount(s.own,w,n); dd,ii=cKDTree(P).query(F,k=4); ww=1/(dd+1e-4)**2; ww/=ww.sum(1)[:,None]
        s.up=sp.csr_matrix((ww.ravel(),(np.repeat(np.arange(len(F)),4),ii.ravel())),shape=(len(F),n))
        s.land_f=f('land'); s.z=f('zsmooth'); g=lambda n:f(n).reshape(-1,12)
        s.tsurf,s.tsl,s.storm=g('tsurf'),g('tsl'),g('storm'); s.ins=g('insol'); s.wind=f('wind').reshape(-1,12,2); s.pg=f('cpgrad').reshape(-1,12,3); s.itcz=g('citcz')
        s.land=s.co(s.land_f); s.zc=s.co(s.z); s.Ts=s.co(s.tsurf); s.Tsl=s.co(s.tsl); s.st=s.co(s.storm)
        s.U=np.hypot(s.wind[...,0],s.wind[...,1])
    def co(s,x):
        x=np.asarray(x,float); 
        return np.bincount(s.own,x*s.fa,s.n)/s.fw if x.ndim==1 else np.stack([np.bincount(s.own,x[:,k]*s.fa,s.n)/s.fw for k in range(x.shape[1])],1)
    def flow(s,m,rot,div,land_fric=.3,cap=30.,rl=1.3e-4,ro=5e-5):
        # edge-normal volume flux (m2/s): rotational and frictional parts of the boundary-layer balance separately weighted
        G=s.pg[:,m]/s.rho; G=.5*(G[s.i]+G[s.j]); f=2*s.om*s.m[:,2]; L=.5*(s.land[s.i]+s.land[s.j])*land_fric; r=ro+(rl-ro)*L; den=r*r+f*f
        k=np.cross(s.m,G); u=rot*(f/den)[:,None]*k-div*(r/den)[:,None]*G
        sp_=np.linalg.norm(u,axis=1); u/=np.sqrt(1+(sp_/cap)**2)[:,None]
        return (u*s.nrm).sum(1)*s.ln
    def op(s,F,K):
        # conservative transport matrix (1/s): dW/dt = M W, upwind advection with edge flux F, diffusion K (m2/s) on edges
        D=K*s.ln/s.d; n=s.n; Fp,Fm=np.maximum(F,0),np.minimum(F,0); D=np.maximum(D-np.abs(F)/2,0) # upwind already mixes |F|d/2
        ij=Fp+D; ji=-Fm+D  # i->j and j->i rates
        M=sp.csr_matrix((np.r_[ij,ji,-ij,-ji],(np.r_[s.j,s.i,s.i,s.j],np.r_[s.i,s.j,s.i,s.j])),shape=(n,n)); return sp.diags(1/s.area)@M
    def divof(s,F): x=np.zeros(s.n); np.add.at(x,s.i,F); np.add.at(x,s.j,-F); return x/s.area
def rel(t): return wsat(t)
