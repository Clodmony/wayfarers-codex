"""known.py <check folder> <known.tsv> [--write] : every run of the check that loses places the net reaches, against the list of known ones. A run not in the list, or one that loses more than its line says, fails by name. A line that no longer loses anything is said, so that it can go.
known.tsv: map, gate, from (graces front behind dead-end), shut (alone, new-game), sure, doubtful, reason. --write prints the lines that are missing (reason ?)."""
import sys,os
O,K=sys.argv[1:3];W='--write' in sys.argv;F={'0':'graces','1':'front','-1':'behind','2':'dead-end'};have={};n=0
for m in('overworld','underground','dlc','burnt'):
    if m=='burnt' and not os.path.exists(f'{O}/{m}.tsv'):continue
    for l in open(f'{O}/{m}.tsv'):
        c=l.rstrip('\n').split('\t');n+=1
        if c[4]=='nospot' or c[4]==c[5]=='0':continue
        k=(m,c[0],F[c[2]],'new-game' if c[3]=='1' else 'alone');a=have.get(k,(0,0,''));have[k]=max(a,(int(c[4]),int(c[5]),c[13][:60]))
known={}
for l in open(K):
    if l.strip() and l[0]!='#':
        c=l.rstrip('\n').split('\t');known[tuple(c[:4])]=(int(c[4]),int(c[5]),c[6])
bad=0
for k,(s,d,p) in sorted(have.items(),key=lambda x:(-x[1][0],-x[1][1])):
    w=known.get(k)
    if w and s<=w[0] and d<=w[1]:continue
    if W:print(*k,s,d,w[2] if w else '?',sep='\t');continue
    bad+=1;print('FAIL ',*k,f'loses {s} places over sure steps, {d} over doubtful ones',f'(known: {w[0]}, {w[1]})' if w else '(not in the list)',p)
if not W:
    for k in known:
        if k not in have:print('  no longer lost, take it out of the list:',*k)
    empty=[k for k,v in known.items() if v[2] in('','?')]
    if empty:bad+=1;print('FAIL  without a reason:',*empty[:5])
    if n<1500:bad+=1;print('FAIL  only',n,'runs in the check, it did not finish')
    print(f'{n} runs, {len(have)} lose places, {len(known)} known, {bad} failed')
sys.exit(bool(bad) and not W)
