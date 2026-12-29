"""tablecheck.py <new tables folder> <old tables folder> [--judge] : what a build's tables must hold, else exit 1.
1 ends: every place (points.json) that a moved-ends list names has its end in the table, and the end is a point a step arrives at.
2 bosses: every boss marker has ground of the table within 3 m (1.8 m up or down) or an end; the ones without are listed in ends-none.tsv with a reason, a new one fails.
3 jumps (--judge): every step that is a jump in the new table and was not a jump in the old one is asked at the judge; one that passes as a plain walk (letters S or E, both walking speeds) fails.
4 doubt (--judge): a step that was sure and is doubtful now fails when the judge passes it at every speed.
5 falls (--judge): a plain walk that goes down more than 4 m, steeper than 60 degrees, is traced with the judge's body; one that falls 1 m or more fails.
6 trust (--judge): a step that is sure now and was not in the old table fails when the judge refuses it at every speed (only the first group: the burnt city and the dungeons have worlds of their own). Not counted: a step through a gate of judge-old.tsv that is refused for one of the things named there; the judge stands in the place as it was before the gate opened.
The judge walks on the shapes of the game and is not in the repository: $ROUTE_DATA/judge (pairs.py, rawf.py, bin/jfall).
The old folder is the last accepted build, whose jumps are taken as checked."""
import sys,os,json,math,subprocess,collections,zlib,numpy as np
new,old=map(os.path.abspath,sys.argv[1:3]);T=os.path.dirname(os.path.abspath(__file__));sys.path.insert(0,T);H=os.environ['ROUTE_DATA']+'/judge';JP=H+'/pairs.py';os.chdir(os.environ['ROUTE_WORK']);os.makedirs('out',exist_ok=True);W0=os.getcwd();MAPS={'overworld':0,'underground':1,'dlc':2};bad=0
from tab import load
PL=json.load(open(os.environ['ROUTE_POINTS']))
def ends(f,gates=False):
    B=zlib.decompress(open(f,'rb').read()[48:],-15);at=0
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
    for _ in range(3*n):num()
    for _ in range(n):
        for _ in range(num()):
            num();m=B[at];at+=2
            if m&7 in(2,3):num()
            if m&16:num()
    names=[]
    for _ in range(nm):names.append(num());num();k=num();at+=k
    if gates:return names
    c=num();return dict(zip(zip(arr(c),arr(c),arr(c)),zip(arr(c),arr(c),arr(c))))
def first(f):
    """the points of the first group"""
    B=zlib.decompress(open(f,'rb').read()[48:],-15);at=0
    def num():
        nonlocal at
        v=s=0
        while True:
            b=B[at];at+=1;v|=(b&127)<<s;s+=7
            if b<128:return v
    sq,gr,*_=[num() for _ in range(5)];[num() for _ in range(2*sq)];k=num();at+=k;return num()
cm=lambda v:tuple(round(float(x)*100) for x in v);why={l.split('\t')[0]:l.rstrip('\n').split('\t')[1] for l in open(T+'/ends-none.tsv')} if os.path.exists(T+'/ends-none.tsv') else {}
for m,k in MAPS.items():
    f=f'{new}/exact_{m}.bin';P,L=load(f);E=ends(f);arr_in=np.zeros(len(P),bool);arr_in[L[:,1]]=True;Q=P[arr_in];have={tuple(p) for p in Q.tolist()}
    for l in open(T+'/ends-moved.tsv'):
        c=l.rstrip('\n').split('\t')
        if c[0]!=m:continue
        e=next((v for q,v in E.items() if max(abs(a-b) for a,b in zip(q,cm(c[2:5])))<=2),None)
        if e is None or max(abs(a-b) for a,b in zip(e,cm(c[5:8])))>2:print('FAIL  moved end missing',m,c[1]);bad+=1
    dead=[q for q,v in E.items() if v not in have];print(f'{m}: {len(E)} ends, {len(dead)} on a spot no step arrives at')
    n=0
    for x in PL:
        if x['m']!=m or x['k']!='boss':continue
        n+=1;p=cm(x['p'])
        if any(max(abs(a-b) for a,b in zip(q,p))<=2 for q in E):continue
        d=np.abs(Q-np.array(p));ok=((d[:,:2].max(1)<300)&(d[:,2]<180)).any()
        if not ok:
            t=f"p{x['i']}"
            if t in why:print('  known',t,x['name'],'|',why[t])
            else:print('FAIL  boss without an end',m,t,x['name'],x['p']);bad+=1
    print(f'{m}: {n} bosses looked at')
    if '--judge' in sys.argv:
        O,K=load(f'{old}/exact_{m}.bin');G=first(f);p=[tuple(q) for q in P.tolist()];o=[tuple(q) for q in O.tolist()];was={(o[a],o[b]) for a,b,mk in K[:,:3].tolist() if mk&7==3};J=[(p[a],p[b]) for a,b,mk in L[:,:3].tolist() if mk&7==3 and (p[a],p[b]) not in was]
        if J:
            t=f'out/tc-{m}.pts';open(t,'w').write(''.join(' '.join('%.2f'%(v/100) for v in(*a,*b))+'\n' for a,b in J));r=[l for l in subprocess.run(['python3',JP,W0+'/'+t,str(k)],capture_output=True,text=True,cwd=H).stdout.splitlines() if l[:1]!='{'];w=[l for l in r if l.split()[6][:2] in('SS','EE','SE','ES')]
            if len(r)!=len(J):print('FAIL  the judge answered',len(r),'of',len(J));bad+=1
            for l in w[:10]:print('FAIL  a walk marked as a jump',m,l[:110])
            bad+=len(w)
        print(f'{m}: {len(J)} new jumps asked')
        # 4: a step that was sure and is doubtful now, though the judge passes it at all four speeds; the mod goes round doubtful steps
        sure={(o[a],o[b]) for a,b,mk in K[:,:3].tolist() if not mk&8};now={(p[a],p[b]) for a,b,mk in L[:,:3].tolist() if not mk&8};J=[(p[a],p[b]) for a,b,mk in L[:,:3].tolist() if mk&8 and (p[a],p[b]) in sure and (p[a],p[b]) not in now] # two points can hold a sure step and a doubtful one
        if J:
            t=f'out/tc-{m}.pts';open(t,'w').write(''.join(' '.join('%.2f'%(v/100) for v in(*a,*b))+'\n' for a,b in J));r=[l for l in subprocess.run(['python3',JP,W0+'/'+t,str(k)],capture_output=True,text=True,cwd=H).stdout.splitlines() if l[:1]!='{'];w=[l for l in r if not set(l.split()[6])&set('NX?')]
            if len(r)!=len(J):print('FAIL  the judge answered',len(r),'of',len(J));bad+=1
            for l in w[:10]:print('FAIL  a sure step became doubtful',m,l[:110])
            bad+=len(w)
        print(f'{m}: {len(J)} steps newly doubtful asked')
        # 5: a plain walk that goes down more than 4 m and steeper than 60 degrees: the player gets no word about the fall
        W=[(p[a],p[b]) for a,b,mk in L[:,:3].tolist() if mk&7==0 and not mk&16 and p[a][2]-p[b][2]>400 and p[a][2]-p[b][2]>1.73*((p[a][0]-p[b][0])**2+(p[a][1]-p[b][1])**2)**.5]
        # the judge's own body is traced (bin/jfall): one that leaves the ground for 1 m or more needs a drop
        if W:
            t=f'out/tc-{m}.pts';open(t,'w').write(''.join(' '.join('%.2f'%(v/100) for v in(*a,*b))+'\n' for a,b in W));r=subprocess.run(['python3',H+'/rawf.py',W0+'/'+t,str(k),'r 4,r 1.5',H+'/bin/jfall'],capture_output=True,text=True,cwd=H).stdout.splitlines()
            if len(r)<len(W)*2:print('FAIL  the trace answered',len(r),'of',len(W)*2);bad+=1
            q=sorted({l.split('|')[0] for l in r if l.split('|')[2].split()[0]=='there' and float(l.split('|')[2].split()[1])>=1});bad+=len(q)
            for l in q[:10]:print('FAIL  a fall without a word',m,l)
        print(f'{m}: {len(W)} steep walks of more than 4 m traced')
        # 6: a step sure now that was doubtful or not there, refused by the judge at all four speeds
        was_there={l.split('\t')[0]:l.split('\t')[1].split('|') for l in open(T+'/judge-old.tsv') if l[0]!='#'};gate=ends(f,True);gone={(p[a],p[b]):was_there[str(gate[th])] for a,b,th in L[:,[0,1,5]].tolist() if th>=0 and str(gate[th]) in was_there}
        J=[(p[a],p[b]) for a,b,mk in L[:,:3].tolist() if not mk&8 and mk&7!=4 and a<G and b<G and (p[a],p[b]) not in sure]
        if J:
            t=f'out/tc-{m}.pts';open(t,'w').write(''.join(' '.join('%.2f'%(v/100) for v in(*a,*b))+'\n' for a,b in J));r=[l for l in subprocess.run(['python3',JP,W0+'/'+t,str(k)],capture_output=True,text=True,cwd=H).stdout.splitlines() if l[:1]!='{'];w=[l for l in r if set(l.split()[6])<=set('NX')]
            if len(r)!=len(J):print('FAIL  the judge answered',len(r),'of',len(J));bad+=1
            n=len(w);w=[l for l in w if not any(' '.join(l.split()[8:]).removeprefix('0.00 ').startswith(t) for t in gone.get((tuple(cm(l.split()[:3])),tuple(cm(l.split()[3:6]))),()))]
            if n>len(w):print(f'  known {n-len(w)} steps refused for what is gone behind their gate (judge-old.tsv)')
            for l in w[:10]:print('FAIL  sure, but the judge refuses it',m,l[:110])
            bad+=len(w)
        print(f'{m}: {len(J)} newly sure steps asked')
print('tablecheck:','FAILED, %d faults'%bad if bad else 'passed');sys.exit(bad>0)
