"""cmp.py <reach installed> <reach new> [allow.tsv] : the count against the installed build. Every place, before and after the fire, from The First Step and from the graces: won, lost, and every way that got much longer (more than 1.5 times and 60 m) by name. allow.tsv: state, start, place, reason (tabs). Exit 1 if a place is lost or a way much longer without a reason."""
import sys,json,os
P={str(x['i']):x for x in json.load(open(os.environ['ROUTE_POINTS']))};Q=json.load(open(os.environ['ROUTE_POINTS']))
rd=lambda f:{tuple(l.split('\t')[:3]):float(l.split('\t')[3]) for l in open(f)};a,b=rd(sys.argv[1]),rd(sys.argv[2]);bad=0
W={tuple(l.rstrip('\n').split('\t')[:3]):l.rstrip('\n').split('\t')[3] for l in open(sys.argv[3]) if l.strip() and l[0]!='#'} if len(sys.argv)>3 and os.path.exists(sys.argv[3]) else {}
nm=lambda i:(lambda x:f"p{x['i']} {x['name'][:44]} ({x['m']} {' '.join('%d'%c for c in x['p'])})")(Q[int(i)])
for s in('before','after'):
    for f in('first','graces'):
        A={k[2]:v for k,v in a.items() if k[:2]==(s,f)};B={k[2]:v for k,v in b.items() if k[:2]==(s,f)}
        if not A or not B:print('FAIL  no count for',s,f);bad+=1;continue
        won=B.keys()-A.keys();lost=sorted(A.keys()-B.keys(),key=int);lg=sorted((i for i in A.keys()&B.keys() if B[i]>1.5*A[i]+60),key=int);sh=sum(A[i]>1.5*B[i]+60 for i in A.keys()&B.keys())
        print(f'{s} the fire, from {f}: {len(A)} -> {len(B)}, won {len(won)}, lost {len(lost)}, much longer {len(lg)}, much shorter {sh}')
        for t,L in(('lost',lost),('longer',lg)):
            for i in L:
                w=W.get((s,f,i));bad+=w is None
                if t=='lost' or w is None or len(L)<40:print('  ','known' if w else 'FAIL ',t,nm(i),'%.0f m'%A[i]+('' if t=='lost' else ' -> %.0f m'%B[i]),'| '+w if w else '')
print('count against the installed build:','FAILED, %d without a reason'%bad if bad else 'passed');sys.exit(bad>0)
