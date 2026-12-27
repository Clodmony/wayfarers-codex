"""graces.py <graces.tsv> [accept] : the end of graces.sh. A grace is locked in when it reaches less than a third of what the old network reaches from it (or fewer than 40 places where that has more). Known ones and known losses stand in graces.json.gz."""
import sys,json,gzip,os,collections
K=os.path.dirname(os.path.abspath(__file__))+'/graces.json.gz';P=json.load(open(os.environ['ROUTE_POINTS']));G={}
for l in open(sys.argv[1],errors='replace'):
    f=l.rstrip('\n').split('\t')
    if 'OUT' in f[0] and len(f)>7:G[f[1]]=(f[2],f[3],int(f[4]),int(f[5]),json.loads(f[7]))
if len(G)<300:print('graces: only',len(G),'graces counted');sys.exit(2)
lock={g for g,(n,m,a,b,l) in G.items() if a>0 and (b<a/3 or b<40<a)}
if sys.argv[2:]==['accept']:
    json.dump({'locked':sorted(lock),'lost':{g:v[4] for g,v in G.items() if v[4]}},gzip.open(K,'wt'));print('taken as known:',len(lock),'graces locked in');sys.exit()
o=json.load(gzip.open(K,'rt')) if os.path.exists(K) else {'locked':[],'lost':{}};S=collections.OrderedDict()
for g,v in G.items():
    n=set(v[4])-set(o['lost'].get(g,()))
    if n and g not in lock:S.setdefault(frozenset(n),[]).append(g)
new=sorted(lock-set(o['locked']),key=int);print(len(G),'graces,',len(lock),'locked in, of them new:',len(new),'| no longer locked in:',*[P[int(g)]['name'] for g in o['locked'] if g not in lock],'| new losses:',len(S))
for g in sorted(lock,key=int):print('  LOCKED'+(' NEW' if g in new else ''),g,*G[g][:4],[round(c) for c in P[int(g)]['p']])
for v,g in sorted(S.items(),key=lambda t:-len(t[1]))[:20]:print(f"  LOST {len(v)} from {len(g)} graces, first {G[g[0]][0]}: {', '.join('p%d %s'%(i,P[i]['name'][:24]) for i in sorted(v)[:5])}")
sys.exit(1 if new or S else 0)
