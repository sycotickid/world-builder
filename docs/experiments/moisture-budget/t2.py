from fit import *
def rep(n,P,W=None):
    av=lambda q,x:np.average(x[q],weights=a[q]); r=full(M_,P); line(n,r); A,O=P.sum(1),OP.sum(1)
    g=r['regs']; print('    Af %.0f/%.0f Aus %.0f/%.0f | rain err train %.3f'%(*g['Africa'],*g['Australia'],J(P,M_.W)[1]),'| held-out monthly rms mm/mo', ' '.join(f"{k} {np.sqrt(np.mean([np.average((P[:,m]-OP[:,m])[AC[k]]**2,weights=a[AC[k]]) for m in range(12)])):.0f} r{np.corrcoef(A[AC[k]],O[AC[k]])[0,1]:.2f}" for k in('Africa','Australia')),'|',' '.join(f'{k[:6]}{v-MC[k]:+.2f}' for k,v in r['corr'].items() if v-MC[k]<-.06),flush=True)
if __name__=='__main__':
    M_.W=np.ones((w.n,12)); M_.B=np.ones((w.n,4))
    for n,d in(('master','runs/base/earth'),('A','runs/A/earth')): rep(n,np.fromfile(R+d+'/p12.f32','<f4').reshape(-1,12))
    base=json.load(open(sys.argv[1]))
    for x in ['']+sys.argv[2:]:
        kv={**base,**eval('dict(%s)'%x)}; P=M_.run(**kv); rep(x or 'fit '+str({k:float('%.3g'%v) for k,v in base.items()}),P)
