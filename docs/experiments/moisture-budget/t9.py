from t2 import *
def z837(P):
    o=[];A,O=P.sum(1),OP.sum(1)
    for q in(a>0,L):
        b=((la[q]+90)//10).astype(int).clip(0,17); m=lambda x:np.bincount(b,a[q]*x[q],18); W_=np.bincount(b,a[q],18); g=W_>0; o.append(np.sqrt(np.sum((m(A)-m(O))[g]**2/W_[g])/W_.sum()))
    return 'zonal vs P.837 all %.0f land %.0f'%tuple(o)
if __name__=='__main__':
    M_.W=np.ones((w.n,12)); M_.B=np.ones((w.n,4))
    for d in('runs/base/earth','runs/A/earth'): print(d,z837(np.fromfile(R+d+'/p12.f32','<f4').reshape(-1,12)))
    f2=json.load(open('tmp/f2.json')); base={**f2,'bl':.5,'rot':.8}
    for x in sys.argv[1:]:
        P=M_.run(**{**base,**eval('dict(%s)'%x)}); rep(x,P); print('   ',z837(P))
