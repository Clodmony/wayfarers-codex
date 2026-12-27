"""tab.py : a table (XNET5) as arrays, cached beside it. As a program: tab.py <table.bin> near x y z r  (points, their legs out and in) | tab.py <table.bin> rows <legs.tsv> (how many of the + rows are in, both ends known, missing ones to stdout)"""
import sys,zlib,os,hashlib,numpy as np
def load(f):
    D=open(f,'rb').read();c=os.path.join(os.environ.get('ROUTE_WORK','.'),'cache',hashlib.md5(D).hexdigest()+'.npz')
    if os.path.exists(c):z=np.load(c);return z['P'],z['L']
    B=zlib.decompress(D[48:],-15);at=0
    def num():
        nonlocal at
        v=s=0
        while True:
            b=B[at];at+=1;v|=(b&127)<<s;s+=7
            if b<128:return v
    def arr(n):
        o=[];t=0
        for _ in range(n):v=num();t+=-((v+1)>>1) if v&1 else v>>1;o.append(t)
        return o
    sq,gr,n,ou,nm=[num() for _ in range(5)];arr(sq);arr(sq)
    for _ in range(gr):k=num();at+=k;num()
    P=np.array([arr(n) for _ in range(3)]).T;L=[]
    for i in range(n):
        t=i
        for _ in range(num()):
            v=num();t+=-((v+1)>>1) if v&1 else v>>1;m,cl=B[at],B[at+1];at+=2;fl=num() if m&7 in(2,3) else 0;th=num() if m&16 else -1;L.append((i,t,m,cl,fl,th))
    L=np.array(L);os.makedirs(os.path.dirname(c),exist_ok=True);np.savez(c,P=P,L=L);return P,L
if __name__=='__main__':
    P,L=load(sys.argv[1]);cm=lambda t:np.array([round(float(v)*100) for v in t])
    if sys.argv[2]=='near':
        c=cm(sys.argv[3:6]);d=np.abs(P-c).max(1);I=np.flatnonzero(d<float(sys.argv[6])*100);I=I[np.argsort(d[I])]
        for i in I[:15]:
            print(i,(P[i]/100).tolist())
            for w,a,b in(('out',0,1),('in',1,0)):print('   ',w,[(int(l[b]),(P[l[b]]/100).tolist(),'m%d c%d f%d t%d'%tuple(l[2:6])) for l in L[L[:,a]==i]][:8])
    else:
        K={tuple(p):i for i,p in enumerate(P.tolist())}
        def f(t):
            c=cm(t).tolist()
            for dx in(0,-1,1):
                for dy in(0,-1,1):
                    for dz in(0,-1,1):
                        k=K.get((c[0]+dx,c[1]+dy,c[2]+dz))
                        if k is not None:return k
        E={(a,b) for a,b in L[:,:2].tolist()};n=[0,0,0]
        for l in open(sys.argv[3]):
            c=l.split()
            if not c or c[0]!='+':continue
            a,b=f(c[1:4]),f(c[4:7]);k=2 if a is None or b is None else 0 if (a,b) in E else 1;n[k]+=1
            if k:print('no point' if k==2 else 'not in',l.rstrip())
        print('in %d, missing with both points %d, a point unknown %d'%tuple(n))
