from ev import *
w=World('earth'); rho=np.nan_to_num(np.fromfile(R+'data/obs_rho.f32','<f4').astype(float)); To=np.fromfile(R+'runs/base/observed/t12.f32','<f4').reshape(-1,12)
sea=~L&(np.abs(la)<60)&(w.tsl.min(1)>0); qs=(.622*es(w.tsl)/1013*1200).mean(1); r=OV/wsat(w.tsl).mean(1); rh=rho/qs
A=np.c_[np.ones(sea.sum()),r[sea]]; c=np.linalg.lstsq(A*np.sqrt(a[sea])[:,None],rh[sea]*np.sqrt(a[sea]),rcond=None)[0]; print('surface RH = %.2f + %.2f r'%tuple(c),'corr',np.corrcoef(r[sea],rh[sea])[0,1],'mean',np.average(rh[sea],weights=a[sea]),'rms',np.std(rh[sea]-A@c))
for b in range(-60,60,10):
    q=sea&(la>=b)&(la<b+10); print(b,'RH',np.average(rh[q],weights=a[q]).round(2),'r',np.average(r[q],weights=a[q]).round(2),'T mod-obs',np.average((w.tsl-To)[q].mean(1),weights=a[q]).round(1))
for b in(60,70,-70): q=(la>=b)&(la<b+10); print(b,'T mod-obs',np.average((w.tsurf-To)[q].mean(1),weights=a[q]).round(1), 'rO',np.average(r[q],weights=a[q]).round(2))
