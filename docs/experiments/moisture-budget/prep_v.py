import sys; sys.path.insert(0,'/path/to/scratch/py')
from budget import *
from scipy.interpolate import RegularGridInterpolator as RG
D=R+'data/p836/'; g=lambda n:np.load(D+n+'.npz')['arr_0'].astype(float)
ps=['01','02','03','05','1','2','3','5','10','20','30','50','60','70','80','90','95','99']; x=np.array([.1,.2,.3,.5,1,2,3,5,10,20,30,50,60,70,80,90,95,99])/100
def mean(k):
    q=np.stack([g(f'v4_{k}_{p}') for p in ps]); w=np.concatenate([[x[0]],np.zeros(17)])
    w[:]=0; w[0]+=x[0]; w[-1]+=1-x[-1]; d=np.diff(x); w[:-1]+=d/2; w[1:]+=d/2; return np.tensordot(w,q,1)
la,lo=g('v4_lat'),g('v4_lon'); print(la.shape,la[0,0],la[-1,0],lo[0,0],lo[0,-1])
p,a,e,P=load(R+'runs/base/earth/'); L=e>=0; lat=np.degrees(np.arcsin(p[:,2])); lon=np.degrees(np.arctan2(p[:,1],p[:,0]))%360
yy=la[:,0]; s=1 if yy[1]>yy[0] else -1
out={k:RG((yy[::s],lo[0]%360 if lo[0,-1]<360 else np.r_[lo[0,:-1],360.]),mean(k)[::s],bounds_error=False,fill_value=None)(np.c_[lat,lon]) for k in('v','rho','vsch')}
for k,v in out.items(): v.astype('<f4').tofile(R+f'data/obs_{k}.f32')
V=out['v']; M=lambda q,x:np.average(x[q],weights=a[q]); T=np.abs(lat)<20
print('global',M(a>0,V),'ocean',M(~L,V),'land',M(L,V),'trop ocean',M(T&~L,V),'trop land',M(T&L,V),'eq',M(np.abs(lat)<10,V))
for n,r in regions(p,a,e,True).items(): print(n,round(M(r,V),1),'scale km',round(M(r,out['vsch']),2),'rho',round(M(r,out['rho']),1))
O=np.fromfile(R+'runs/base/observed/p12.f32','<f4').reshape(-1,12).sum(1); print('obs P',M(a>0,O),'residence days',M(a>0,V)/M(a>0,O)*365.25)
# column RH with real T
To=np.fromfile(R+'runs/base/observed/t12.f32','<f4').reshape(-1,12); es=6.112*np.exp(17.62*To/(243.12+To)); 
for n,f in dict(model=lambda e_:1.5+1.6*e_).items(): print('wsat',n,'trop land',M(T&L,f(es).mean(1)),'sea',M(T&~L,f(es).mean(1)),'glob',M(a>0,f(es).mean(1)))
ev=out['rho']*461.5*(To.mean(1)+273.15)/1e5; print('surf RH trop land',M(T&L,ev/es.mean(1)),'sea',M(T&~L,ev/es.mean(1)))
r=V/(1.5+1.6*es).mean(1)
print('V/wsat by lat land sea'); 
for b in range(-80,90,10):
    q=(lat>=b)&(lat<b+10); print(b,*(round(M(q&z,y),2) if (q&z).sum() else '-' for z in(L,~L) for y in(r,V,O)))
