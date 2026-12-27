"""many.py : spec/many.jsonl for the fast count: every door alone, every pair of one dungeon, every three doors of the ten big dungeons, each once with shared graces and once with each network its own player ("own: ")"""
import json,os,itertools,collections
HERE=os.path.dirname(os.path.abspath(__file__));os.chdir(os.environ.get("SC",HERE));import sys;sys.path.insert(0,HERE);from spec import dungeon
r=lambda f:[json.loads(l) for l in open(f'spec/{f}.jsonl')];S=r('single')
BIG='m10_00 m11_00 m35_00 m13_00 m14_00 m15_00 m16_00 m20_00 m20_01 m21_00 m21_01 m21_02 m28_00 m41_02'.split()
U=collections.defaultdict(list)
for x in S:
    if 'lose' not in x:U[dungeon(x['name'].split()[1].split('+')[0])].append(x)
L=S+r('fresh')+r('pair')
for d in BIG:
    for t in itertools.combinations(U[d],3):L.append(dict(name='shut '+' & '.join(x['name'][5:].split('+')[0] for x in t),base='all',off=sorted({f for x in t for f in x['off']})))
L+=[{**x,'name':'own: '+x['name'],'own':True} for x in L]
open('spec/many.jsonl','w').writelines(json.dumps(x)+'\n' for x in L);print(len(L),'states')
