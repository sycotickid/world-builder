from wv import *
import time
HV=2400. # vapor scale height (m), observed P.836
class Model:
    def __init__(s,w):
        s.w=w; n=w.n
        # share of the vapor column that passes over the relief on each cell face: 5 points along the face
        t=np.cross(w.m,w.nrm); q=np.stack([w.m+t*(x*w.ln/w.a)[:,None] for x in(-.4,-.2,0,.2,.4)]); q/=np.linalg.norm(q,axis=2)[...,None]
        s.ft=cKDTree(w.fp); z=w.z[s.ft.query(q.reshape(-1,3))[1]].reshape(5,-1); s.ce1=np.exp(-np.maximum(z,0)/HV).mean(0)
        s.cf=np.exp(-np.maximum(w.z,0)/HV); s.cc=w.co(s.cf); s.upz=np.maximum(w.z,0)
        # terrain gradient on the fine mesh by least squares on 6 nearest
        _,nb=s.ft.query(w.fp,k=7); nb=nb[:,1:]; p=w.fp; e=np.stack([-p[:,1],p[:,0],0*p[:,0]],1); e/=np.maximum(np.linalg.norm(e,axis=1),1e-9)[:,None]; no=np.cross(p,e)
        d=w.fp[nb]-p[:,None]; x=(d*e[:,None]).sum(2)*w.a; y=(d*no[:,None]).sum(2)*w.a; dz=w.z[nb]-w.z[:,None]
        xx,yy,xy=(x*x).sum(1),(y*y).sum(1),(x*y).sum(1); bx,by=(x*dz).sum(1),(y*dz).sum(1); D=xx*yy-xy*xy; s.g=np.stack([(yy*bx-xy*by)/D,(xx*by-xy*bx)/D],1)
        s.wo=(w.wind*s.g[:,None]).sum(2).clip(-.4,.3) # m/s
        s.sea=w.land_f<.5; s.pet=np.where(s.sea[:,None],0,.25+.17*np.maximum(w.tsurf,0)) # mm/day, engine
        s.ice=np.clip((-1.-w.tsl)/1.5,0,1) # sea ice share
        s.ws0=wsat(w.tsl)
    def run(s,k0=.33,n=2.,phi=.15,rot=1.,Dm=2e6,Dt=5e5,Ds=0.,CE=1.15e-3,gust=2.2,oro=.3,tau=75.,wtg=1.,wT=2.,lz=(20.,35.),wl=1.,t0=4.86,aa=11.4,r0=.37,syn=8.,rh0=.39,rh1=.63,tlat=(12.,32.),spin=3,pic=3,budget=False,bl=1.,sh=1.,gq=0.,cg=60.,rd=2.5,sg=.7,git=2,ks=0.,usc=.75,cap=150.,bb=4.,tol=1e-9,turc=2.,steps=2):
        w=s.w; N=w.n; s.ce=s.ce1**bl; al=np.abs(w.lat); dt=365.25/12/steps
        ws=s.ws0
        if wtg>0:
            # free troposphere above the tropics is nearly uniform along a parallel and set by the warm, convecting sea
            b=np.clip(((w.flat+90)/2).astype(int),0,89); Tm=np.zeros((90,12)); sea=s.sea&(w.tsl.min(1)>0)
            for m in range(12):
                wt=w.fa*np.exp(np.clip(w.tsl[:,m]-30,-40,10)/wT)*sea; num=np.bincount(b,wt*w.tsl[:,m],90); den=np.bincount(b,wt,90); ker=np.exp(-.5*(np.arange(-8,9)/3.)**2)
                Tm[:,m]=np.convolve(num,ker,'same')/np.maximum(np.convolve(den,ker,'same'),1e-30)
            k=wtg*np.clip((lz[1]-np.abs(w.flat))/(lz[1]-lz[0]),0,1)[:,None]; x=np.clip((w.flat+90)/2-.5,0,89); i0=x.astype(int).clip(0,88); f=(x-i0)[:,None]; Tz=Tm[i0]*(1-f)+Tm[i0+1]*f
            ws=wsat(np.where(s.sea[:,None],w.tsl*(1-k)+Tz*k,w.tsl*(1-k*wl)+Tz*k*wl))
        bar=np.clip((np.abs(np.degrees(np.arcsin(w.m[:,2])))-tlat[0])/(tlat[1]-tlat[0]),0,1); bar=bar*bar*(3-2*bar)
        X=.6*w.co(ws[:,0]); S=np.full(len(w.fa),.5*cap); out=np.zeros((len(w.fa),12)); Wout=np.zeros((N,12)); SH=np.zeros((len(w.fa),12)); B=np.zeros((N,4)); Ms=[]; lus={}
        U=np.sqrt((usc*w.U)**2+gust**2+(syn*np.minimum(w.storm,1))**2); rhoq=.622*es(np.maximum(w.tsl,-1.8))/1013*1.2e0*1000 # g/m3
        oc=s.sea[:,None]*(1-s.ice); ga=CE*U*oc*DAY/1000*1 # mm/day per (g/m3)*m/s: CE*U[m/s]*g/m3 -> g/m2/s ; *86400/1000 mm/day
        fl=[w.flow(m,rot,phi)*s.ce for m in range(12)]; s.fl=fl; s.Kp=(Dt,Dm,Ds,bar)
        if gq>0:
            kw=dict(locals()); keys='bl phi rot Dm Dt Ds CE gust oro wtg wT lz wl t0 aa r0 syn rh0 rh1 usc cap bb steps pic tlat spin'.split(); kw={k:kw[k] for k in keys}
            P=None
            for _ in range(git):
                fw=s.extra if P is None and hasattr(s,'extra') and False else (None if P is None else s.gill(P+sh*s.SH,gq,cg,rd,sg)); s.add=fw; P=s.run(gq=0.,**kw)
            s.add=s.gill(P+sh*s.SH,gq,cg,rd,sg); P=s.run(gq=0.,**kw); s.add=None; return P
        if getattr(s,'add',None) is not None: fl=[f+x*s.ce for f,x in zip(fl,s.add)]
        for m in range(12):
            st=.5*(w.st[w.i,m]+w.st[w.j,m]); K=(Dt+(Dm-Dt)*bar+Ds*st)*s.ce; Ms.append(w.op(fl[m],K).tocsr()*DAY)
        mid=np.clip((np.abs(w.flat)-25)/15,0,1); mid=mid*mid*(3-2*mid)
        seq=[m for m in range(12-spin,12)]+list(range(12))
        C=sp.diags(s.cc)
        for it,m in enumerate(seq):
            rec=it>=spin; wo=s.wo[:,m]/HV*DAY*oro; h=ga[:,m]*rhoq[:,m]*rh1*.937/ws[:,m] # evaporation falls by X/HV (g/m3)
            ev0=ga[:,m]*rhoq[:,m]*(.98-rh0*.937)
            for st in range(steps):
                X0=X
                for _ in range(pic):
                    Xf=w.up@X; r=np.maximum(Xf/ws[:,m],1e-3); rate,sl2=s.rain(r,wo,t0,aa,r0)
                    Pf=rate*Xf*s.cf; Sn,El=s.soil(S,Pf,m,dt,cap,bb)
                    # implicit in X: sink (linearised with the slope of the closure), evaporation deficit
                    sink=w.co(Pf)/X; sl_=w.co(sl2*Xf*s.cf)/X; hh=w.co(h)
                    A=sp.diags(s.cc/dt+sl_+hh)-Ms[m]
                    b=s.cc*X0/dt+(sl_-sink)*X+w.co(ev0)+w.co(El)
                    X=np.maximum(s.solve(A,b,X,(m,)),1e-3)
                Xf=w.up@X; r=np.maximum(Xf/ws[:,m],1e-3); rate,_=s.rain(r,wo,t0,aa,r0); Pf=rate*Xf*s.cf; S=Sn
                if rec:
                    out[:,m]+=Pf/steps*365.25/12; SH[:,m]+=(s.pet[:,m]-El)*(~s.sea)/steps*365.25/12; Wout[:,m]+=X*s.cc/steps
                    B+=np.stack([Ms[m]@X,w.co(ev0)-hh*X,w.co(El),w.co(Pf)],1)/steps*365.25/12
        s.SH=SH; s.r=r; s.B=B; s.W=Wout; return out
    def gill(s,P,gq,cg,rd,sg):
        # steady response of the lower troposphere to rain heating that departs from the zonal mean (Gill 1980)
        w=s.w; key=(cg,rd)
        if getattr(s,'gk',None)!=key:
            r=1/(rd*DAY); n=w.n; i,j=w.i,w.j; c=np.zeros((n,3,3)); d=w.p[j]-w.p[i]
            for a_,b_,sg_ in((i,j,1),(j,i,-1)):
                dd=d*sg_; pr=dd-w.p[a_]*(dd*w.p[a_]).sum(1)[:,None]; np.add.at(c,a_,pr[:,:,None]*pr[:,None,:])
            ci=np.linalg.pinv(c,rcond=1e-6)
            def gm(a_,b_,sg_):
                dd=d*sg_; pr=dd-w.p[a_]*(dd*w.p[a_]).sum(1)[:,None]; return np.einsum('nij,nj->ni',ci[a_],pr)/w.a
            ga_,gb=gm(i,j,1),gm(j,i,-1); G=[sp.csr_matrix((np.r_[ga_[:,k],gb[:,k],-ga_[:,k],-gb[:,k]],(np.r_[i,j,i,j],np.r_[j,i,i,j])),shape=(n,n)) for k in range(3)]
            m=len(i); av=sp.csr_matrix((np.full(2*m,.5),(np.r_[np.arange(m),np.arange(m)],np.r_[i,j])),shape=(m,n)); f=2*w.om*w.m[:,2]; den=r*r+f*f
            dn=sp.csr_matrix((np.r_[1/w.d,-1/w.d],(np.r_[np.arange(m),np.arange(m)],np.r_[j,i])),shape=(m,n))
            # normal velocity = -(r dphi/dn)/den + f (k x grad phi).n/den
            t=np.cross(w.nrm,w.m) # (m x G).n = G.(n x m)
            rotp=sum(sp.diags(t[:,k]*f/den)@av@G[k] for k in range(3)); V=rotp-sp.diags(r/den)@dn; s.V=sp.diags(w.ln)@V
            Dv=sp.diags(1/w.area)@sp.csr_matrix((np.r_[np.ones(m),-np.ones(m)],(np.r_[i,j],np.r_[np.arange(m),np.arange(m)])),shape=(n,m))
            s.lu=sl.splu((sp.identity(n)*r+cg*cg*Dv@s.V).tocsc()); s.gk=key
        b=np.clip(((w.lat+90)/4).astype(int),0,44); out=[]
        for m in range(12):
            q=w.co(P[:,m])/30.44*np.clip((35-np.abs(w.lat))/10,0,1); z=np.bincount(b,q*w.area,45)/np.bincount(b,w.area,45); q=(q-z[b])*2.5e6/DAY # W/m2
            s.ph=s.lu.solve(-cg*cg*gq*q/1.2e8); out.append(sg*(s.V@s.ph))
        return out
    def rain(s,r,wo,t0,aa,r0):
        # rate (1/day) and its slope d(rate r)/dr: Bretherton pickup with a shortest turnover t0, orographic lift, saturation excess
        ex=67.*np.exp(-np.minimum(aa*(r-r0),60.)); D=1/(t0+r*ex); b=D; db=ex*(aa*r-1)*D*D
        q=b+wo*r; lee=q<.1*b; R=np.where(lee,.1*b,q); dR=np.where(lee,.1*db,db+wo); x=r>1
        R=R+np.where(x,(r-1)*5.,0); dR=dR+np.where(x,5.,0); return R,np.maximum(R+r*dR,R)
    def soil(s,S,P,m,dt,cap,bb):
        # implicit bucket: storage gains rain less runoff P*(S/cap)^bb, loses PET*min(1,S/(0.75 cap)) (Manabe 1969)
        q=~s.sea; x0=S[q]/cap; p=P[q]*dt/cap; e=s.pet[q,m]*dt/cap; x=x0.copy()
        for _ in range(12):
            y=np.clip(x,0,1); wet=x<.75; f=x-x0-p*(1-y**bb)+e*np.where(wet,y/.75,1); g=1+p*bb*y**(bb-1)+e*np.where(wet,1/.75,0); x=np.clip(x-f/g,0,1)
        Sn=S.copy(); Sn[q]=x*cap; E=np.zeros(len(S)); E[q]=np.minimum(x/.75,1)*e*cap/dt; return Sn,E
    def solve(s,A,b,x0,key):
        d=1/A.diagonal(); A=A.tocsr(); x,info=sl.bicgstab(A,b,x0=x0,rtol=1e-8,atol=0,M=sp.diags(d),maxiter=400); s.its=getattr(s,'its',0)+1
        if info: print('solver',info)
        return x
