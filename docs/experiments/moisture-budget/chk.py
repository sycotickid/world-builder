from wv import *
w=World('earth'); n=w.n; print('area ok',w.area.sum()/(4*np.pi*w.a**2), 'wsat',dict(zip([0,10,20,25,27,30],wsat(np.array([0,10,20,25,27,30])).round(1))))
g=lambda k:np.nan_to_num(np.fromfile(R+f'data/obs_{k}.f32','<f4').astype(float),nan=0.); V=w.co(g('v')); 
To=w.co(np.fromfile(R+'runs/base/observed/t12.f32','<f4').reshape(-1,12)); Po=w.co(np.fromfile(R+'runs/base/observed/p12.f32','<f4').reshape(-1,12))
V=np.where(np.isfinite(V),V,0); M=lambda q,x:np.average(x[q],weights=w.area[q]); al=w.area>0
print('V global',M(al,V)); ws=wsat(To).mean(1); r=V/ws; P=Po.sum(1)/365.25
T20=np.abs(w.lat)<20; sea=w.land<.1; lnd=w.land>.9
for nm,z in(('tropsea',T20&sea),('tropland',T20&lnd),('midsea',(np.abs(w.lat)>30)&(np.abs(w.lat)<60)&sea),('midland',(np.abs(w.lat)>30)&(np.abs(w.lat)<60)&lnd)):
    print(nm,'mean r',M(z,r).round(2),'bins r: P, P/V per day')
    for lo in np.arange(.2,1.1,.1):
        q=z&(r>=lo)&(r<lo+.1)
        if q.sum()>15: print('  %.2f n%4d P %.2f  rate %.3f Breth %.2f'%(lo+.05,q.sum(),M(q,P),M(q,P)/M(q,V),np.exp(11.4*(lo+.05-.522))))
# implied water budget with the engine's flow and the observed annual column
for rot,dv in((1,1),(1,.34),(1,.25)):
    C=np.zeros(n);dd=np.zeros(n)
    for m in range(12):
        F=w.flow(m,rot,dv); dd+=w.divof(F)/12; F=F*.5*(V[w.i]+V[w.j]); C+=-w.divof(F)/12*DAY
    print('flow',rot,dv,'convergence of observed vapor mm/day by lat (obs P):')
    print(' '.join(f'{b}:{M((w.lat>=b)&(w.lat<b+10),C):.1f}({M((w.lat>=b)&(w.lat<b+10),P):.1f})' for b in range(-60,60,10)))
print('mean surf wind sea',M(sea,w.co(w.U).mean(1)),'trop sea',M(sea&T20,w.co(w.U).mean(1)),'20-40',M(sea&(np.abs(w.lat)>20)&(np.abs(w.lat)<40),w.co(w.U).mean(1)),'40-60',M(sea&(np.abs(w.lat)>40)&(np.abs(w.lat)<60),w.co(w.U).mean(1)))
