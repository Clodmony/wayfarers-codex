"""gates.py <mod folder/map> : gates.jsonl -> gates.tsv for bin/gates; use = every gate that can be shut (city states, lifts, ladders, descents and hidden walls stay as they are)"""
import json,sys,os,re,math
# the mod's own lines of doorways (doors.rs): place and direction, better than a statue's place
D={int(a):(float(x),float(y),float(z),float(w),float(h)) for a,x,y,z,w,h in re.findall(r'\bdoor\(\s*([0-9]+),\s*\[(-?[0-9.]+), (-?[0-9.]+), (-?[0-9.]+)\],\s*(-?[0-9.]+),\s*([0-9.]+),',open(os.environ.get('SRC','wt')+'/crates/codex-core/src/paths/doors.rs').read())}
o=open(sys.argv[1]+'/gates.tsv','w')
for l in open(sys.argv[1]+'/gates.jsonl'):
    g=json.loads(l);f=g['front'] or [0,0];d=D.get(g['id']) if g['id'] else None;r=math.radians(d[3]) if d else 0
    if d:
        n=[math.sin(r),-math.cos(r)];s=-1 if g['front'] and n[0]*f[0]+n[1]*f[1]<0 else 1;f=[s*n[0],s*n[1]];g['at']=d[:3]
    use=g['kind'] in('one_way','door','scripted','key','lever','event','seal','boss','flood')
    print(g['k'],g['id'],g['kind'],','.join(map(str,g['flags'])) or '-',*g['at'],(2*bool(d)+int(bool(g['front']))),*f,int(g['open_fresh'] or g['free']),int(use),*(g.get('area') or [0,0]),sep='\t',file=o)

# rides: a gate of their own each, if they have one -> links.tsv (a b gate, both ends, entity), one line a direction
n=sum(1 for _ in open(sys.argv[1]+'/gates.jsonl'));p=open(sys.argv[1]+'/links.tsv','w')
for l in open(sys.argv[1]+'/links.jsonl'):
    x=json.loads(l);k=-1;g=x['gate']
    if g and g['flags']:k=n;n+=1;print(k,g['id'] or x['entity'],'link',','.join(map(str,g['flags'])),*x['from'],0,0,0,int(g['through'] or g['free']),1,0,0,sep='\t',file=o)
    for a,b,q,r in((x['a'],x['b'],x['from'],x['to']),)+(((x['b'],x['a'],x['to'],x['from']),) if x['two'] else ()):print(a,b,k,*q,*r,x['entity'],sep='\t',file=p)
