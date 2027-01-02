import sys,re,json,subprocess,os; sys.path.insert(0,'/path/to/scratch/py')
from budget import *
src=open('/home/user/wt/natural-biomes/crates/worldcore/tests/earth_climate.rs').read()
REG=[(m[0],*[float(x) for x in m[1:5]],np.array([float(x) for x in m[6].split(',')])) for m in re.findall(r'\("([^"]+)", ([-\d.]+), ([-\d.]+), ([-\d.]+), ([-\d.]+), \[([^\]]+)\], \[([^\]]+)\]\)',src[src.index('const REGIONS'):])]
band=[l for l in open(R+'harness_base.txt') if re.match(r'\s+-?\d+\.\.\s',l)]
OBS={}
for l in band:
    lo=int(l.split('..')[0]); c=l.split('|'); OBS[lo]=(float(c[1].split()[1]),float(c[3].split()[1]))
p,a,e,_=load(R+'runs/A/earth/'); L=e>=0; la=np.degrees(np.arcsin(p[:,2])); lo=np.degrees(np.arctan2(p[:,1],p[:,0]))
G=regions(p,a,e,True); MC=dict(India=.92,**{'West Africa':.96,'N Australia':.96,'S Africa':.96,'Amazon':.85,'Siberia':.96,'Mediterranean':.81,'Central US':.90,'Tibet':.09,'W Europe':.51,'Canada':.98,'Sahara':.78,'E Antarctica':.36,'Greenland':.22})
T0=np.fromfile(R+'runs/A/earth/t12.f32','<f4').reshape(-1,12)
b2=((la+90)/3).astype(int).clip(0,59)
def crit(P,T=T0):
    A=P.sum(1); r={}; sa=sl=wa=wl=0
    for b,(oa,ol) in OBS.items():
        m=(la>=b)&(la<b+10); w=np.cos(np.radians(b+5)) if 0 else a[m].sum(); x=np.average(A[m],weights=a[m]); sa+=w*(x-oa)**2; wa+=w
        ml=m&L
        if ml.sum(): w=a[ml].sum(); sl+=w*(np.average(A[ml],weights=a[ml])-ol)**2; wl+=w
    r['Pall']=(sa/wa)**.5; r['Pland']=(sl/wl)**.5; r['gP']=np.average(A,weights=a); r['lP']=np.average(A[L],weights=a[L])
    Ta=T.mean(1); nh=la>=0; su=np.where(nh,P[:,3:9].sum(1),A-P[:,3:9].sum(1))/np.maximum(A,1e-9)
    th=20*Ta+np.where(su>=.7,280,np.where(su>=.3,140,0)); na=L&(la>-60); E=T.max(1)<10; B=~E&(A<th); W=B&(A<th/2)
    s=lambda m:100*a[m&na].sum()/a[na].sum(); r['B']=s(B); r['BWh']=s(W&(Ta>=18)); 
    r['C']=s(~E&~B&(T.min(1)>-3)&(T.min(1)<18)); r['A']=s(~E&~B&(T.min(1)>=18))
    d={}
    for n,a0,a1,o0,o1,op in REG:
        m=L&(la>=a0)&(la<=a1)&(lo>=o0)&(lo<=o1); x=np.average(P[m],axis=0,weights=a[m]); d[n]=np.corrcoef(x,op)[0,1]
    r['corr']=d; r['worst']=min(d[n]-MC[n] for n in d)
    for n in('Congo','Amazon','tropical >800km'): r[n]=np.average(A[G[n]],weights=a[G[n]])
    j=L&(np.abs(la)<60); pe=np.maximum(300+25*Ta+.05*np.maximum(Ta,0)**3,100); q=np.log(np.maximum(A,1)/pe+.02)
    mz=np.bincount(b2[j],(q*a)[j],60)/np.maximum(np.bincount(b2[j],a[j],60),1e-9); g=np.average(q[j],weights=a[j]); r['zs']=1-np.average((q[j]-mz[b2[j]])**2,weights=a[j])/np.average((q[j]-g)**2,weights=a[j])
    return r
def show(n,r): print(f"{n:34} Pall {r['Pall']:4.0f} Pland {r['Pland']:4.0f} gP {r['gP']:5.0f} lP {r['lP']:4.0f} | B {r['B']:.1f} BWh {r['BWh']:.1f} A {r['A']:.1f} C {r['C']:.1f} | Congo {r['Congo']:5.0f} Amz {r['Amazon']:5.0f} int {r['tropical >800km']:5.0f} | zs {r['zs']:.3f} worst {r['worst']:+.2f} "+' '.join(f'{k[:5]}{v-MC[k]:+.2f}' for k,v in r['corr'].items() if v-MC[k]<-.03),flush=True)
class Sim:
    def __init__(s,k=0,threads=2,draft=False):
        env=dict(os.environ,MEMO='1',RAYON_NUM_THREADS=str(threads)); env.pop('DRAFT',None)
        s.out=f'{R}tmp/s{k}_{os.getpid()}'; s.p=subprocess.Popen(['nice','-n','8',R+'diag_k','tune'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,env=env)
    def run(s,kv):
        s.p.stdin.write(s.out+' '+' '.join(f'{k}={v:.6g}' for k,v in kv.items())+'\n'); s.p.stdin.flush(); assert s.p.stdout.readline().strip()=='ok'
        return np.fromfile(s.out,'<f4').reshape(-1,12)
if __name__=='__main__':
    for n in('master','branch'):
        d=R+f'runs/k_{n}/earth/'; show('file '+n,crit(np.fromfile(d+'p12.f32','<f4').reshape(-1,12),np.fromfile(d+'t12.f32','<f4').reshape(-1,12)))
    d=R+'runs/base/observed/'; show('observed',crit(np.fromfile(d+'p12.f32','<f4').reshape(-1,12),np.fromfile(d+'t12.f32','<f4').reshape(-1,12)))
    s=Sim()
    for l in sys.argv[1:]: show(l,crit(s.run({k:float(v) for k,v in (x.split('=') for x in l.split(',') if x)})))
