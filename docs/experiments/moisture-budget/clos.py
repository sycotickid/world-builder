from ev import *
To=np.fromfile(R+'runs/base/observed/t12.f32','<f4').reshape(-1,12).astype(float); z=np.maximum(e,0); Ts=To+.0065*z[:,None]; A=OP.sum(1)/365.25; V0=OV*np.exp(z/2400) # sea-level equivalent
# uniform tropical free troposphere from the warm sea
w=World('earth'); M_=Model(w); 
b=np.clip(((la+90)/2).astype(int),0,89); sea=~L; Tz=np.zeros_like(Ts)
for m in range(12):
    wt=a*np.exp(np.clip(Ts[:,m]-30,-40,10)/2)*sea; n_=np.bincount(b,wt*Ts[:,m],90); d=np.bincount(b,wt,90); ker=np.exp(-.5*(np.arange(-8,9)/3.)**2); t=np.convolve(n_,ker,'same')/np.maximum(np.convolve(d,ker,'same'),1e-30); Tz[:,m]=np.interp(la,np.arange(90)*2-89,t)
k=np.clip((35-abs(la))/15,0,1)[:,None]; ws=wsat(Ts*(1-k)+Tz*k); wm=ws.mean(1); r=V0/wm; rate=A/OV; low=z<800
zones={'trop sea':sea&(abs(la)<20),'trop land':L&(abs(la)<20)&low,'sub sea':sea&(abs(la)>20)&(abs(la)<35),'sub land':L&(abs(la)>20)&(abs(la)<35)&low,'mid sea':sea&(abs(la)>35)&(abs(la)<60),'mid land':L&(abs(la)>35)&(abs(la)<60)&low}
print('wsat trop',np.average(wm[zones['trop sea']],weights=a[zones['trop sea']]))
bins=np.arange(.1,1.1,.07); print('r        ',' '.join(f'{x+.035:6.2f}' for x in bins))
for n,q in zones.items(): print(f'{n:10}',' '.join((f'{1000*np.average(rate[q&(r>=x)&(r<x+.07)],weights=(a*OV)[q&(r>=x)&(r<x+.07)]):6.0f}' if (q&(r>=x)&(r<x+.07)).sum()>40 else '     -') for x in bins))
B=np.exp(11.4*(r-.522)); 
for tau in(3,4,5): pass
for lab,f in(('.33r2',.33*r**2),('breth cap 4d',1/(4+67/np.exp(11.4*(r-.522))*r)),('breth r+.05 cap 4',1/(4+67/np.exp(11.4*(r-.472))*r)),('.33r3*1.4',.45*r**3)):
    q=low; print(lab,' '.join(f'{1000*np.average(f[q&(r>=x)&(r<x+.07)]):6.0f}' for x in bins),'rms P', np.sqrt(np.average((f*OV-A)[q]**2,weights=a[q])).round(2))
from scipy.optimize import minimize
q=low&(abs(la)<60)
for lab,g,x0 in(('power',lambda x:x[0]*r**x[1],[.3,2]),('exp+cap',lambda x:1/(x[0]+67*r/np.exp(x[1]*(r-x[2]))),[4,11.4,.5]),('hill',lambda x:x[0]/(1+(x[1]/r)**x[2]),[.25,.6,4])):
    h=lambda x:np.average((np.sqrt(np.maximum(g(x),0)*OV)-np.sqrt(A))[q]**2,weights=a[q]); s_=minimize(h,x0,method='Nelder-Mead'); tr=q&~(AC['Africa']|AC['Australia']); print(lab,s_.x.round(3),s_.fun**.5, 'Africa mean',np.average((g(s_.x)*OV)[AC['Africa']],weights=a[AC['Africa']])*365)
g=lambda x:1/(x[0]+67*r/np.exp(x[1]*(r-x[2])))
q=low&(abs(la)<60)&~(AC['Africa']|AC['Australia']); h=lambda x:np.average((np.sqrt(np.maximum(g(x),0)*OV)-np.sqrt(A))[q]**2,weights=a[q])
s_=minimize(h,[5,12,.4],method='Nelder-Mead'); print('held out',s_.x.round(3),s_.fun**.5,'Af',np.average((g(s_.x)*OV)[AC['Africa']],weights=a[AC['Africa']])*365,'Aus',np.average((g(s_.x)*OV)[AC['Australia']],weights=a[AC['Australia']])*365)
h2=lambda x:h([x[0],11.4,x[1]]); s_=minimize(h2,[5,.4],method='Nelder-Mead'); print('a=11.4 fixed',s_.x.round(3),s_.fun**.5)
