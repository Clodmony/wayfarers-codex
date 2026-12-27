"""spec.py : (full-save.flags, the flags and items of a save with everything done, is not in the repository; without it that one state is left out) out/gates.tsv -> spec/{base,single,fresh}.jsonl. One line per state, fields as in state-count.rs.
base: everything open, nothing opened, Codex100. single: each door once shut with everything else open (a key door or seal without its key as well). fresh: a whole dungeon with nothing opened, everything outside open."""
import csv,json,os,re,collections
HERE=os.path.dirname(os.path.abspath(__file__));os.chdir(os.environ.get('SC',HERE)) # SC: the folder of one run, with spec/ and out/
G=list(csv.DictReader(open('out/gates.tsv'),delimiter='\t',quoting=csv.QUOTE_NONE))
STATE={f for g in G if g['kind'].startswith('State') for f in g['flags'].split(',') if f}
F=lambda g:[f for f in g['flags'].split(',') if f and f not in STATE]
K=lambda g:[k.split('x')[0] for k in g['keys'].split(',') if k]
def dungeon(i):
    """the map a gate's number belongs to: 14001560 m14_00, 1035461602 the open tile, a small number its own"""
    s=str(i);return f'm{s[:2]}_{s[2:4]}' if len(s)==8 else f'm60_{s[2:4]}_{s[4:6]}' if len(s)==10 and s[:2]=='10' else f'm61_{s[2:4]}_{s[4:6]}' if len(s)==10 else 'hand'
if __name__=='__main__':
    w=lambda n,L:open(f'spec/{n}.jsonl','w').writelines(json.dumps(x)+'\n' for x in L) or print(n,len(L))
    full=os.environ.get('ROUTE_DATA','')+'/full-save.flags';c=open(full).read().split() if os.path.exists(full) else [];fl=[int(x) for x in c if 'x' not in x];it={x.split('x')[0]:int(x.split('x')[1]) for x in c if 'x' in x}
    w('base',[dict(name='all open',base='all',full=True),dict(name='nothing opened',full=True)]+([dict(name='Codex100',on=fl,counts=it,full=True)] if c else []))
    by=collections.OrderedDict()
    for g in G:
        f=tuple(sorted(set(F(g))));
        if f and g['kind']!='Lift':by.setdefault(f,[]).append(g)
    S=[]
    for f,L in by.items():
        ids=sorted({g['id'] for g in L});S.append(dict(name='shut '+'+'.join(ids),base='all',off=[int(x) for x in f]))
        k=sorted({k for g in L if g['kind'] in('Key','Seal') for k in K(g)})
        if k:S.append(dict(name='shut, no key '+'+'.join(ids),base='all',off=[int(x) for x in f],lose=[int(x) for x in k]))
    w('single',S)
    D=collections.defaultdict(set);B=collections.defaultdict(set)
    for g in G:
        D[dungeon(g['id'])]|=set(F(g))
        if g['kind']=='Boss':B[dungeon(g['id'])]|=set(F(g))
    n=[dict(name='fresh '+d,base='all',off=sorted(map(int,f))) for d,f in sorted(D.items()) if f and d!='hand']
    n+=[dict(name='doors shut, bosses beaten '+d,base='all',off=sorted(map(int,f-B[d]))) for d,f in sorted(D.items()) if f-B[d] and B[d] and d!='hand'];w('fresh',n)
    # pairs: every two doors of one dungeon shut together
    U=collections.defaultdict(list)
    for x in S:
        if 'lose' not in x:U[dungeon(x['name'].split()[1].split('+')[0])].append(x)
    w('pair',[dict(name=f"shut {a['name'][5:].split('+')[0]} & {b['name'][5:].split('+')[0]}",base='all',off=sorted(set(a['off']+b['off']))) for d,L in U.items() if d!='hand' for i,a in enumerate(L) for b in L[i+1:]])
    # the middle of the game. bare: only these bosses beaten, nothing else opened. played: everything else a player can open himself, without the later bosses
    keys={k for g in G for k in K(g)};late={'8107','8175','8176'};held=lambda drop:{k:(40 if k=='8000' else 4) for k in keys-drop}
    M=10000850,;GO=10000800,;W=14000850,;RE=14000800,;RA=1252380800,9130;GF=11000850,;RY=16000800,16000850,16000860;MO=11000800,11000501;END=[1252520800,13000800,13000850,15000800,15000850,12040800,12050800,9112,11050800,11050850,20000800,2050480800]+[int(x) for x in STATE]
    AC=sorted(int(f) for f in D['m14_00']-B['m14_00'])
    T=[('after Margit',M,GO+W+RE+RA+GF+RY+MO,late,[]),('after Godrick, before the Red Wolf',M+GO,W+RE+RA+GF+RY+MO,late,[]),('after the Red Wolf, Academy doors shut',M+GO+W,RE+RA+GF+RY+MO,late,AC),('after the Red Wolf, doors opened',M+GO+W,RE+RA+GF+RY+MO,late,[]),('after Rennala, before Radahn',M+GO+W+RE,RA+GF+RY+MO,late,[]),('after Radahn',M+GO+W+RE+RA,GF+RY+MO,late,[]),('before Morgott',M+GO+W+RE+RA+GF+RY,MO,late,[]),('after Morgott',M+GO+W+RE+RA+GF+RY+MO,(),set(),[])]
    import re
    PT=json.load(open(os.environ['ROUTE_POINTS']));NAME={'Rusty Key':8010,'Academy Glintstone Key':8109,'Carian Inverted Statue':8111,'Drawing-Room Key':8134,'Discarded Palace Key':8169,'Imbued Sword Key':8186,'Sewer-Gaol Key':8197,'Gaol Upper Level Key':2008005,'Gaol Lower Level Key':2008006,'Storeroom Key':2008013,'Rold Medallion':8107,'Dectus Medallion (Left)':8105,'Dectus Medallion (Right)':8106,'Haligtree Secret Medallion (Left)':8175,'Haligtree Secret Medallion (Right)':8176}
    pick={f"p{x['i']}":g for x in PT for n,g in NAME.items() if n in x['name']};found=set(map(str,pick.values()));print('keys lying in the world:',len(found),'without a place:',[n for n,g in NAME.items() if str(g) not in found])
    w('own',[dict(name=n+', each network its own player',on=list(on),counts={k:c for k,c in held(dr).items() if k not in found},pick=pick,play=True,own=True,deny=list(no)+END+shut) for n,on,no,dr,shut in T[:2]+T[3:]]+[dict(name='the whole game, each network its own player',counts={k:c for k,c in held(set()).items() if k not in found},pick=pick,play=True,own=True,events=True,deny=sorted(map(int,STATE)))])
    w('middle',[x for n,on,no,dr,shut in T for x in(dict(name=n+', bare',on=list(on),counts=held(dr)),dict(name=n+', played',on=list(on),counts=held(dr),play=True,deny=list(no)+END+shut))])
