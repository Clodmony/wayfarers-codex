"""judge-run.py <run folder> [accept] : the end of states.sh. Fails when a state loses a place that known.json.gz does not name for it, or when a door with a front cannot be passed from there. accept: takes this run's losses as the known ones."""
import json,sys,gzip,csv,os,collections,itertools
D=sys.argv[1];K=os.path.dirname(os.path.abspath(__file__))+'/known.json.gz'
P={f"p{x['i']}":x for x in json.load(open(os.environ['ROUTE_POINTS']))}
r=lambda f:{x['name']:x for x in map(json.loads,filter(str.strip,open(D+'/out/'+f)))}
A=r('many.jsonl')|r('base.jsonl');N={n:{i for i,_ in x['lost']} for n,x in A.items()}
g=[x for x in csv.DictReader(open(D+'/out/fronts.tsv'),delimiter='\t') if x['net']=='new' and float(x['open'])>1 and float(x['shut'])<min(2.5,float(x['open'])*.8)]
if sys.argv[2:]==['accept']:
    json.dump({'fronts':[x['id'] for x in g],'lost':{n:sorted(v) for n,v in N.items() if v}},gzip.open(K,'wt'));print('taken as known:',sum(map(bool,N.values())),'states,',len(g),'doors');sys.exit()
o=json.load(gzip.open(K,'rt'));bad=[x['id'] for x in g if x['id'] not in o['fronts']];new=[];back=0
for n,v in N.items():
    k=set(o['lost'].get(n,()))
    if v-k:new.append((len(v-k),n,v-k))
    back+=len(k-v)
# one line per different loss, the state with the fewest doors first
S=collections.OrderedDict()
for c,n,v in sorted(new,key=lambda t:(t[1].count('&'),-t[0])):S.setdefault(frozenset(v),[]).append(n)
print(len(A),'states |',sum(bool(v) for v in N.values()),'lose a place against the old network | newly lost in',len(new),'states | known losses that are mended:',back,'| doors not passable from their front:',len(g),'of them new:',len(bad),*bad)
for v,n in sorted(S.items(),key=lambda t:-len(t[0]))[:25]:print(f"  LOST {len(v)} in {len(n)} states, first {n[0][:80]}: {', '.join(i+' '+P[i]['name'][:24] for i in sorted(v,key=lambda i:(P[i]['k'] not in('boss','grace'),int(i[1:])))[:4])}")
sys.exit(1 if new or bad else 0)
