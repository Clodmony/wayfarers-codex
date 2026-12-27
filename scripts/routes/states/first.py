"""first.py <first.tsv> : the end of `state-count first`. Fails when a place is lost to a lift that is not switched on yet and first-known.tsv gives no reason, when a lift can never be switched on, or when no such lift is found at all. The run "shut" starts with every gate shut, each opened only from the side the game opens it from; a gate that stays shut there is no fault by itself, only a place lost behind it is."""
import sys,json,os
P={f"p{x['i']}":x for x in json.load(open(os.environ['ROUTE_POINTS']))};W={}
for l in open(os.path.dirname(os.path.abspath(__file__))+'/first-known.tsv'):
    c=l.rstrip('\n').split('\t')
    if len(c)>2 and l[0]!='#':W[c[0],c[1]]=c[2]
R=[l.rstrip('\n').split('\t') for l in open(sys.argv[1])];runs=[c for c in R if c[0]=='RUN'];lost=[(c[1],c[2]) for c in R if c[0]=='LOST'];new=[x for x in lost if x not in W];bad=len(new)
if len(runs)<2:print('FAIL  no lift that waits for its other stop was found');bad+=1
for c in runs:
    if c[4] and c[1]!='shut':print('FAIL  never switched on in the run',c[1]+':',c[4]);bad+=1
for r,i in new[:25]:print('FAIL  lost to a first-time player, run',r+':',i,P[i]['name'][:44],P[i]['m'],*('%d'%v for v in P[i]['p']))
full=next((c for c in runs if c[1]=="shut"),None);bad+=full is None
print(f"first-time player: {full[3] if full else 'NO COUNT'} of {full[2] if full else 0} places with every gate shut at the start; {len(runs)-2} lifts wait for their other stop, {runs[0][3] if runs else 0} of {runs[0][2] if runs else 0} places reached, {len(lost)} lost, {len(new)} of them without a reason");sys.exit(bad>0)
