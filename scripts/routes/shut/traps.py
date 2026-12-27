"""traps.py <mod folder> : gates.jsonl's dead ends that a player can walk onto -> <map>/trap.tsv"""
import json,sys,collections
O=collections.defaultdict(set)
for l in open(sys.argv[1]+'/gates.jsonl'):
    r=json.loads(l)
    if r['what']!='trap':continue
    m='burnt' if r['city']=='burnt' else r['map']
    for x in r['rows']:
        if x['in']:O[m].add((r['gates'][0][0],*[round(v,2) for v in x['at']]))
for m in('overworld','underground','dlc','burnt'):open(f'{sys.argv[1]}/{m}/trap.tsv','w').writelines(' '.join(map(str,x))+'\n' for x in sorted(O[m]))
print({m:(len({x[0] for x in v}),len(v)) for m,v in O.items()})
