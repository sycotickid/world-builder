from t9 import *
f2=json.load(open('tmp/f2.json')); kv={**f2,'bl':.5,'rot':.8,'gq':0.,'oro':.4,'pic':6}; json.dump(kv,open('tmp/final.json','w'))
t=time.process_time(); tw=time.time(); P=M_.run(**kv); print('CPU s',time.process_time()-t,'wall',time.time()-tw)
rep('FINAL earth',P); print('   ',z837(P)); r=full(M_,P); print('corr change',{k:round(float(v-MC[k]),2) for k,v in r['corr'].items()}); print('closure %',100*r['clos']); print({k:(round(r[k],1)) for k in('BWh','B','A','C')})
ow=w.area*(w.land<.5); lw=w.area*(w.land>=.5); B=M_.B
print('global mm/yr: E sea+land',np.sum((B[:,1]+B[:,2])*w.area)/w.area.sum(),'P',np.sum(B[:,3]*w.area)/w.area.sum(),'transport sum',np.sum(B[:,0]*w.area)/w.area.sum())
Bf=w.up@B; 
print('budget   in  Esoil  rain | W obsW'); WW=w.up@M_.W.mean(1)
for n,q in G.items(): print(f'{n:25}',*(round(float(np.average(Bf[q,k],weights=a[q]))) for k in(0,2,3)),'|',round(float(np.average(WW[q],weights=a[q])),1),round(float(np.average(OV[q],weights=a[q])),1),'rain obs',round(float(np.average(OP.sum(1)[q],weights=a[q]))))
resid=w.a*0; gw=np.average(WW,weights=a); print('residence days',gw/np.average(P.sum(1),weights=a)*365.25, 'obs',np.average(OV,weights=a)/np.average(OP.sum(1),weights=a)*365.25)
P.astype('<f4').tofile('tmp/rain_earth.f32')
q_=json.loads(json.dumps(lat_share(P),default=float)); print({k:round(q_[k],3) for k in('zonal_share_ai','desert_along_parallel','east_west_ratio')})
