from ev import *
from PIL import Image,ImageDraw
import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
def sheet(path,items):
    k=cKDTree(p).query(metrics.xyz.reshape(-1,3))[1].reshape(360,720)
    f,ax=plt.subplots((len(items)+1)//2,2,figsize=(15,3.9*((len(items)+1)//2))); 
    for x,(t,v,vm,cm) in zip(ax.ravel(),items): i=x.imshow(v[k],extent=(-180,180,-90,90),vmin=vm[0],vmax=vm[1],cmap=cm); x.contour(metrics.LO,metrics.LA,(e>=0)[k].astype(float),[.5],colors='k',linewidths=.4); x.set_title(t,fontsize=9); x.set_ylim(-65,75); plt.colorbar(i,ax=x,shrink=.7)
    plt.tight_layout(); plt.savefig(path,dpi=70); plt.close()
if __name__=='__main__':
    w=World('earth'); M_=Model(w); kv=eval('dict(%s)'%sys.argv[1]); P=M_.run(**kv); line(str(kv),full(M_,P)); A=P.sum(1);O=OP.sum(1); W=w.up@M_.W.mean(1); q=(0,3000); 
    B=w.up@M_.B
    print('E sea by lat',[(b,round(float(np.average(B[(la>=b)&(la<b+10)&~L,1],weights=a[(la>=b)&(la<b+10)&~L])))) for b in range(-60,70,10)], 'E land Congo/Amz/Med', [round(float(np.average(B[z,2],weights=a[z]))) for z in(G['Congo'],G['Amazon'])])
    sheet(sys.argv[2],[('rain model',A,q,'YlGnBu'),('rain observed',O,q,'YlGnBu'),('log2 rain ratio',np.log2((A+50)/(O+50)),(-2,2),'RdBu'),('water ratio log2',np.log2(W/np.maximum(OV,1)),(-1,1),'RdBu'),('DJF diff mm/month',(P[:,[11,0,1]]-OP[:,[11,0,1]]).mean(1),(-200,200),'RdBu'),('JJA diff',(P[:,5:8]-OP[:,5:8]).mean(1),(-200,200),'RdBu')])
