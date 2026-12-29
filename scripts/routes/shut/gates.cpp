// gates <net folder (dump)> <mod folder (t2_dump)> <out prefix> [threads] : every group of gates shut (alone, and all that are shut in a new game), what the net reaches and the mod does not.
// gates.tsv in the mod folder comes from gates.py. -> <out>.tsv rows, <out>.steps the ways that bring the places back, step by step with what the mod does with each
#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <map>
#include <mutex>
#include <queue>
#include <sstream>
#include <string>
#include <thread>
#include <unordered_map>
#include <unordered_set>
#include <vector>
using namespace std;typedef unsigned u32;
struct V{float x,y,z;};
#pragma pack(push,1)
struct NE{int a,b,set;float cost,len;char g,one,fl,pad;};
struct ME{u32 a,b;float cost;u32 marks;};
#pragma pack(pop)
template<class T>vector<T> rd(const string&f){FILE*h=fopen(f.c_str(),"rb");if(!h){fprintf(stderr,"no %s\n",f.c_str());exit(2);}fseek(h,0,2);size_t n=ftell(h);rewind(h);vector<T> v(n/sizeof(T));if(fread(v.data(),1,n,h)!=n)exit(2);fclose(h);return v;}
static bool sureG(char g){return strchr("PSEDHFWOh",g);}
struct Gate{int k;long id;string kind;vector<long> flags;V at;int hasF;float fx,fy;bool fresh;bool use;float half=1.5,ax=0,ay=0;vector<array<int,2>> held;};
// one network: base steps (no gate) put together to blocks that reach each other, the rest as steps between blocks
struct Cond{vector<int> comp;int nc=0;vector<int> hd,to;vector<int> gh,gt,gs;int n;
 void build(int N,const vector<array<int,3>>&E){n=N;vector<int> h(N+1,0);size_t m=0;for(auto&e:E)if(e[2]==0)h[e[0]+1]++,m++;for(int i=0;i<N;i++)h[i+1]+=h[i];vector<int> t(m);{auto p=h;for(auto&e:E)if(e[2]==0)t[p[e[0]]++]=e[1];}
  comp.assign(N,-1);vector<int> low(N,0),num(N,0),st,ptr(N);int c=0;vector<int> call;for(int i=0;i<N;i++)ptr[i]=h[i];
  for(int s=0;s<N;s++)if(!num[s]){call.push_back(s);num[s]=low[s]=++c;st.push_back(s);while(!call.empty()){int u=call.back();if(ptr[u]<h[u+1]){int v=t[ptr[u]++];if(!num[v]){num[v]=low[v]=++c;st.push_back(v);call.push_back(v);}else if(comp[v]<0)low[u]=min(low[u],num[v]);}else{call.pop_back();if(!call.empty())low[call.back()]=min(low[call.back()],low[u]);if(low[u]==num[u]){for(;;){int v=st.back();st.pop_back();comp[v]=nc;if(v==u)break;}nc++;}}}}
  vector<pair<int,int>> x;for(int u=0;u<N;u++)for(int i=h[u];i<h[u+1];i++)if(comp[u]!=comp[t[i]])x.push_back({comp[u],comp[t[i]]});sort(x.begin(),x.end());x.erase(unique(x.begin(),x.end()),x.end());hd.assign(nc+1,0);for(auto&p:x)hd[p.first+1]++;for(int i=0;i<nc;i++)hd[i+1]+=hd[i];to.resize(x.size());for(size_t i=0;i<x.size();i++)to[i]=x[i].second;
  vector<array<int,3>> g;for(auto&e:E)if(e[2]&&comp[e[0]]!=comp[e[1]])g.push_back({comp[e[0]],comp[e[1]],e[2]});sort(g.begin(),g.end());g.erase(unique(g.begin(),g.end()),g.end());gh.assign(nc+1,0);for(auto&p:g)gh[p[0]+1]++;for(int i=0;i<nc;i++)gh[i+1]+=gh[i];for(auto&p:g)gt.push_back(p[1]),gs.push_back(p[2]);}
 // seen has nc bytes; adds what the given points reach
 void flood(const vector<int>&from,const vector<char>&shut,vector<char>&seen,vector<int>&q)const{q.clear();for(int s:from){int c=comp[s];if(!seen[c])seen[c]=1,q.push_back(c);}while(!q.empty()){int u=q.back();q.pop_back();for(int i=hd[u];i<hd[u+1];i++)if(!seen[to[i]])seen[to[i]]=1,q.push_back(to[i]);for(int i=gh[u];i<gh[u+1];i++)if(!seen[gt[i]]&&!shut[gs[i]])seen[gt[i]]=1,q.push_back(gt[i]);}}
};
// lists of (gate, passes although shut) that a step stands under
struct Under{map<vector<int>,int> at{{{},0}};vector<vector<int>> l{{}};int of(vector<int> v){sort(v.begin(),v.end());v.erase(unique(v.begin(),v.end()),v.end());auto it=at.find(v);if(it!=at.end())return it->second;l.push_back(v);return at[v]=l.size()-1;}
 vector<char> shut(const vector<char>&g)const{vector<char> r(l.size(),0);for(size_t i=0;i<l.size();i++)for(int x:l[i])if(g[x>>1]&&!(x&1))r[i]=1;return r;}};
// COPY=1: a step the mod holds counts as shut in the net too; then cause (a) cannot be seen
static bool COPY=getenv("COPY")!=nullptr;
int main(int c,char**v){string nd=v[1],md=v[2],out=v[3];int T=c>4?atoi(v[4]):6;auto t0=time(0);
 auto NX=rd<V>(nd+"/nodes.f4");auto NW=rd<NE>(nd+"/edges.bin");auto MX=rd<V>(md+"/nodes.f4");auto MW=rd<ME>(md+"/edges.bin");auto MK=rd<unsigned char>(md+"/marks.u1");
 vector<string> sets;{ifstream h(nd+"/sets.txt");string l;while(getline(h,l))sets.push_back(l);}
 vector<Gate> G;{ifstream h(md+"/gates.tsv");string l;while(getline(h,l)){stringstream q(l);Gate g;string f;int hf,fr,us;q>>g.k>>g.id>>g.kind>>f>>g.at.x>>g.at.y>>g.at.z>>hf>>g.fx>>g.fy>>fr>>us>>g.ax>>g.ay;g.hasF=hf;g.fresh=fr;g.use=us;stringstream r(f);string t;while(getline(r,t,','))if(t!="-")g.flags.push_back(atol(t.c_str()));G.push_back(g);}}
 // the same points in both
 auto key=[](V p){return long(llround(p.x*4))*10000019+llround(p.y*4);};unordered_multimap<long,int> at;at.reserve(MX.size());for(size_t i=0;i<MX.size();i++)if(MK[i]&2)at.emplace(key(MX[i]),i);
 vector<int> n2m(NX.size(),-1),m2n(MX.size(),-1);size_t same=0;auto fold=[](V p){while(p.x>9000)p.x-=10240;return p;};vector<char> far(NX.size(),0);for(size_t i=0;i<NX.size();i++)if(NX[i].x>9000)far[i]=1,NX[i]=fold(NX[i]);for(size_t i=0;i<NX.size();i++){V p=NX[i];for(int dx=-1;dx<2;dx++)for(int dy=-1;dy<2;dy++){V q{p.x+dx*.02f,p.y+dy*.02f,p.z};if((dx||dy)&&key(q)==key(p))continue;auto r=at.equal_range(key(q));for(auto it=r.first;it!=r.second;++it){V m=MX[it->second];if(fabs(m.x-p.x)<.03&&fabs(m.y-p.y)<.03&&fabs(m.z-p.z)<.16){n2m[i]=it->second;if(m2n[it->second]<0||!far[i])m2n[it->second]=i;}}}same+=n2m[i]>=0;}
 size_t ex=0;for(auto k:MK)ex+=k>>1&1;fprintf(stderr,"net %zu points, mod %zu, exact %zu, same %zu (%lds)\n",NX.size(),MX.size(),ex,same,time(0)-t0);
 // the steps the mod holds, the line of each gate
 unordered_map<unsigned long,vector<int>> held;{ifstream h(md+"/held.tsv");long a,b,k,p;while(h>>a>>b>>k>>p){if(!G[k].use)continue;held[(unsigned long)a<<32|b].push_back(k<<1|p);G[k].held.push_back({(int)a,(int)b});}}
 struct Lk{int a,b,k;V p,q;string e;};vector<Lk> LK;{ifstream h(md+"/links.tsv");Lk l;string e;while(h>>l.a>>l.b>>l.k>>l.p.x>>l.p.y>>l.p.z>>l.q.x>>l.q.y>>l.q.z>>l.e){LK.push_back(l);if(l.a<0||l.b<0)continue;MW.push_back({(u32)l.a,(u32)l.b,30,1});if(l.k>=0)held[(unsigned long)l.a<<32|(u32)l.b].push_back(l.k<<1);}fprintf(stderr,"rides beside the graph %zu\n",LK.size());}
 // a gate's further doorways hold what the gate holds near them
 for(size_t i=0;i<G.size();i++)if(G[i].use&&(G[i].hasF&2)&&G[i].held.empty())for(size_t j=0;j<i;j++)if(G[j].use&&G[j].id==G[i].id&&G[j].kind==G[i].kind)for(auto&e:G[j].held)if(hypot(MX[e[0]].x-G[i].at.x,MX[e[0]].y-G[i].at.y)<9)G[i].held.push_back(e);
 for(auto&g:G)if(g.use&&g.kind=="seal"&&!g.hasF&&!g.held.empty()){double x=0,y=0,z=0;for(auto&e:g.held){V p=MX[e[0]],q=MX[e[1]];x+=(p.x+q.x)/2;y+=(p.y+q.y)/2;z+=(p.z+q.z)/2;}size_t n=g.held.size();g.at={float(x/n),float(y/n),float(z/n)};}
 for(auto&g:G){if(!g.use)continue;if(!g.hasF){double x=0,y=0;for(auto&e:g.held){double dx=MX[e[1]].x-MX[e[0]].x,dy=MX[e[1]].y-MX[e[0]].y,l=hypot(dx,dy);if(l<.1)continue;dx/=l;dy/=l;if(dx*x+dy*y<0)dx=-dx,dy=-dy;x+=dx;y+=dy;}double l=hypot(x,y);if(l>.1)g.fx=x/l,g.fy=y/l;}
  for(auto&e:g.held){V p=MX[e[0]],q=MX[e[1]];float s=(p.x-g.at.x)*g.fx+(p.y-g.at.y)*g.fy,t=(q.x-g.at.x)*g.fx+(q.y-g.at.y)*g.fy;if((s>0)==(t>0))continue;float f=s/(s-t),x=p.x+f*(q.x-p.x)-g.at.x,y=p.y+f*(q.y-p.y)-g.at.y;float w=fabs(-g.fy*x+g.fx*y);if(w<8)g.half=max(g.half,w+.6f);}}
 unordered_map<long,vector<int>> cell;auto ck=[](int x,int y){return long(x)*100003+y;};for(size_t i=0;i<G.size();i++)if(G[i].use&&G[i].kind!="link"&&(G[i].fx||G[i].fy))for(int x=int(G[i].at.x/12)-1;x<=int(G[i].at.x/12)+1;x++)for(int y=int(G[i].at.y/12)-1;y<=int(G[i].at.y/12)+1;y++)cell[ck(x,y)].push_back(i);
 auto crosses=[&](V p,V q,vector<int>&r){auto it=cell.find(ck(int((p.x+q.x)/24),int((p.y+q.y)/24)));if(it==cell.end())return;for(int i:it->second){auto&g=G[i];float s=(p.x-g.at.x)*g.fx+(p.y-g.at.y)*g.fy,t=(q.x-g.at.x)*g.fx+(q.y-g.at.y)*g.fy;if((s>0)==(t>0))continue;float f=s/(s-t),x=p.x+f*(q.x-p.x)-g.at.x,y=p.y+f*(q.y-p.y)-g.at.y,z=p.z+f*(q.z-p.z)-g.at.z;if(fabs(-g.fy*x+g.fx*y)>g.half||z<-3||z>4)continue;bool pass=(g.kind=="one_way"||g.kind=="boss")&&(g.hasF&1)&&s>0;r.push_back(i<<1|pass);}};
 // every thing a step of the net opens: which gate is it, by where its steps lie
 vector<vector<int>> setG(sets.size());{map<string,int> oi;vector<string> on;vector<vector<int>> so(sets.size());for(size_t i=0;i<sets.size();i++){stringstream q(sets[i]);string t;while(getline(q,t,';')){size_t p=t.find("opens ");if(p==string::npos)continue;stringstream r(t.substr(p+6));string k;r>>k;if(k=="wall"||k=="sheet"||k=="Phantom"||k=="ladder"||k=="lift")continue;size_t b=t.find('/'),e=b==string::npos?b:t.find('/',b+1);string id=((k=="fog"||k=="Fog"||k=="boss")?"F ":"D ")+(b==string::npos?t:t.substr(t.rfind(' ',b)+1,e-t.rfind(' ',b)-1));auto it=oi.find(id);if(it==oi.end()){it=oi.emplace(id,on.size()).first;on.push_back(id);}so[i].push_back(it->second);}}
  vector<array<vector<float>,3>> mid(on.size());for(auto&e:NW)for(int k:so[e.set]){V p=NX[e.a],q=NX[e.b];mid[k][0].push_back((p.x+q.x)/2);mid[k][1].push_back((p.y+q.y)/2);mid[k][2].push_back((p.z+q.z)/2);}
  vector<vector<int>> og(on.size());int no=0;FILE*fo=fopen((out+".things").c_str(),"w");for(size_t k=0;k<on.size();k++){if(mid[k][0].empty())continue;float m[3];for(int d=0;d<3;d++){auto&v=mid[k][d];nth_element(v.begin(),v.begin()+v.size()/2,v.end());m[d]=v[v.size()/2];}float bd=8;int bg=-1;for(size_t g=0;g<G.size();g++){if(!G[g].use||G[g].kind=="link"||(G[g].kind=="boss"||G[g].kind=="seal")!=(on[k][0]=='F'))continue;float d=hypot(G[g].at.x-m[0],G[g].at.y-m[1]);if(d<bd&&fabs(G[g].at.z-m[2])<5)bd=d,bg=g;}if(bg>=0)for(size_t g=0;g<G.size();g++)if(G[g].use&&G[g].kind==G[bg].kind&&hypot(G[g].at.x-G[bg].at.x,G[g].at.y-G[bg].at.y)<.5&&fabs(G[g].at.z-G[bg].at.z)<1)og[k].push_back(g);no+=bg<0;fprintf(fo,"%s\t%ld\t%.1f\t%zu\t%.1f\t%.1f\t%.1f\n",on[k].c_str(),bg<0?0:G[bg].id,bd,mid[k][0].size(),m[0],m[1],m[2]);}fclose(fo);fprintf(stderr,"things that open: %zu, without a gate of the mod %d\n",on.size(),no);
  for(size_t i=0;i<sets.size();i++)for(int k:so[i])for(int g:og[k])setG[i].push_back(g);}
 vector<int> W;for(size_t i=0;i<G.size();i++)if(G[i].use&&G[i].ax>0)W.push_back(i);auto wet=[](const Gate&g,V p){return fabs(p.x-g.at.x)<=g.ax&&fabs(p.y-g.at.y)<=g.ay&&p.z<g.at.z-1&&p.z>g.at.z-30;};
 Under U;vector<int> nu(NW.size(),0);{vector<vector<pair<size_t,vector<int>>>> f(T);vector<thread> th;for(int t=0;t<T;t++)th.emplace_back([&,t]{vector<int> r;for(size_t i=NW.size()*t/T;i<NW.size()*(t+1)/T;i++){auto&e=NW[i];r.clear();if(!(e.fl&2))crosses(NX[e.a],NX[e.b],r);for(int g:W)if(wet(G[g],NX[e.a])||wet(G[g],NX[e.b]))r.push_back(g<<1);int a=n2m[e.a],b=n2m[e.b];if(COPY&&a>=0&&b>=0){auto it=held.find((unsigned long)a<<32|(u32)b);if(it!=held.end())for(int x:it->second)if(!count(r.begin(),r.end(),x)&&!count(r.begin(),r.end(),x^1))r.push_back(x);}if(e.fl&2)for(auto&l:LK){V p=NX[e.a],q=NX[e.b];auto nr=[](V a,V b){return hypot(a.x-b.x,a.y-b.y)<15&&fabs(a.z-b.z)<6;};if(nr(p,l.p)&&nr(q,l.q)){crosses(p,l.p,r);crosses(l.q,q,r);}if(l.k<0)continue;if((nr(p,l.p)&&nr(q,l.q))||(l.e!="0"&&sets[e.set].find("gate"+l.e)!=string::npos))if(!count(r.begin(),r.end(),l.k<<1))r.push_back(l.k<<1);}for(int g:setG[e.set])if(!count(r.begin(),r.end(),g<<1)&&!count(r.begin(),r.end(),g<<1|1)){float s0=(NX[e.a].x-G[g].at.x)*G[g].fx+(NX[e.a].y-G[g].at.y)*G[g].fy,s1=(NX[e.b].x-G[g].at.x)*G[g].fx+(NX[e.b].y-G[g].at.y)*G[g].fy;r.push_back(g<<1|((G[g].kind=="one_way"||G[g].kind=="boss")&&(G[g].hasF&1)&&s1<s0));}if(!r.empty())f[t].push_back({i,r});}});for(auto&t:th)t.join();for(auto&x:f)for(auto&[i,r]:x)nu[i]=U.of(r);}
 vector<int> mu(MW.size(),0);for(size_t i=0;i<MW.size();i++){auto it=held.find((unsigned long)MW[i].a<<32|MW[i].b);vector<int> r;if(it!=held.end())r=it->second;for(int g:W)if(wet(G[g],MX[MW[i].a])||wet(G[g],MX[MW[i].b]))r.push_back(g<<1);if(!r.empty())mu[i]=U.of(r);}
 // an extra file of ways to put into the net: x y z x y z per line (EXTRA)
 Cond NS,NA,M;{vector<array<int,3>> s,a,m;for(size_t i=0;i<NW.size();i++){auto&e=NW[i];a.push_back({e.a,e.b,nu[i]});if(e.g=='P'||(e.one&&sureG(e.g)))s.push_back({e.a,e.b,nu[i]});}for(size_t i=0;i<MW.size();i++)if(!(MW[i].marks&2))m.push_back({(int)MW[i].a,(int)MW[i].b,mu[i]});vector<thread> th;th.emplace_back([&]{NS.build(NX.size(),s);});th.emplace_back([&]{NA.build(NX.size(),a);});th.emplace_back([&]{M.build(MX.size(),m);});for(auto&t:th)t.join();}
 fprintf(stderr,"blocks: net sure %d, net all %d, mod %d (%lds)\n",NS.nc,NA.nc,M.nc,time(0)-t0);
 vector<int> fh(NX.size()+1,0),fi(NW.size());for(auto&e:NW)fh[e.a+1]++;for(size_t i=0;i<NX.size();i++)fh[i+1]+=fh[i];{auto p=fh;for(size_t i=0;i<NW.size();i++)fi[p[NW[i].a]++]=i;}
 vector<int> mh(MX.size()+1,0),mi(MW.size());for(auto&e:MW)mh[e.a+1]++;for(size_t i=0;i<MX.size();i++)mh[i+1]+=mh[i];{auto p=mh;for(size_t i=0;i<MW.size();i++)mi[p[MW[i].a]++]=i;}
 map<int,int> cand;vector<int> srcM,srcN;{ifstream h(md+"/starts.tsv");string l;while(getline(h,l)){stringstream q(l);string k,i,n;getline(q,k,'\t');getline(q,i,'\t');getline(q,n,'\t');int m=atoi(n.c_str());if(m<0)continue;if(k=="grace"||k=="ride")srcM.push_back(m);if(k!="ride")cand[atoi(i.c_str())]=m;}}
 struct Pl{string id;int n,m,m2;};vector<Pl> P;{ifstream h(nd+"/points.tsv");string i;int k;while(h>>i>>k){if(i[0]!='p'||i.find_first_not_of("0123456789",1)!=string::npos)continue;auto it=cand.find(atoi(i.c_str()+1));P.push_back({i,k,n2m[k],it==cand.end()?-1:it->second});}}
 for(int m:srcM)if(m2n[m]>=0)srcN.push_back(m2n[m]);fprintf(stderr,"%zu places, starts %zu mod %zu net\n",P.size(),srcM.size(),srcN.size());
 // spots on both sides of a gate that both networks hold
 map<long,vector<int>> TR;{ifstream h(md+"/trap.tsv");long i;V p;while(h>>i>>p.x>>p.y>>p.z){int b=-1;float bd=.4;for(size_t n=0;n<MX.size();n++)if(m2n[n]>=0&&!(MK[n]&1)&&fabs(MX[n].x-p.x)<bd&&fabs(MX[n].y-p.y)<bd&&fabs(MX[n].z-p.z)<.3)b=n,bd=max(fabs(MX[n].x-p.x),fabs(MX[n].y-p.y))+1e-3f;if(b>=0)TR[i].push_back(b);}}
 auto spots=[&](const Gate&g,int side){if(side==2){auto it=TR.find(g.id);return it==TR.end()?vector<int>{}:it->second;}vector<pair<float,int>> r;unordered_set<int> had;auto add=[&](int m){if(m2n[m]<0||(MK[m]&1)||!had.insert(m).second)return;V p=MX[m];float s=(p.x-g.at.x)*g.fx+(p.y-g.at.y)*g.fy;if((s>0)!=(side>0)||fabs(p.z-g.at.z)>3)return;float d=hypot(p.x-g.at.x,p.y-g.at.y);if(d<9)r.push_back({d,m});};for(auto&e:g.held)add(e[0]),add(e[1]);sort(r.begin(),r.end());if(r.size()>6)r.resize(6);vector<int> o;for(auto&x:r)o.push_back(x.second);return o;};
 map<vector<long>,vector<int>> by;for(size_t i=0;i<G.size();i++)if(G[i].use&&!G[i].held.empty()&&G[i].kind!="link"){auto k=G[i].flags;if(k.empty())k={-G[i].id};by[k].push_back(i);}
 struct Job{vector<int> g;int side;bool all;int gate;};vector<Job> J;J.push_back({{},0,true,-1});for(auto&[f,g]:by){J.push_back({g,0,false,g[0]});for(int k:g)for(int s:{1,-1}){J.push_back({g,s,false,k});J.push_back({g,s,true,k});}for(int k:g)if(TR.count(G[k].id)){J.push_back({g,2,false,k});break;}}
 atomic<int> nx{0};mutex mu_;vector<string> said,steps;vector<thread> th;
 for(int t=0;t<T;t++)th.emplace_back([&]{vector<int> q;vector<float> D;vector<int> B;for(int j;(j=nx++)<(int)J.size();){auto&o=J[j];vector<char> none(G.size(),0),sh=none;if(o.all){for(size_t i=0;i<G.size();i++)sh[i]=G[i].use&&!G[i].fresh;}for(int g:o.g)sh[g]=1;if(!o.g.empty())for(size_t i=0;i<G.size();i++)if(G[i].kind=="link")for(long f:G[i].flags)if(count(G[o.g[0]].flags.begin(),G[o.g[0]].flags.end(),f))sh[i]=1;
   vector<int> fm,fn;if(o.side==0){fm=srcM;fn=srcN;}else{fm=spots(G[o.gate],o.side);for(int m:fm)fn.push_back(m2n[m]);}if(fm.empty()){lock_guard<mutex> l(mu_);char b[200];snprintf(b,sizeof b,"%ld\t%s\t%d\t%d\tnospot",G[o.gate].id,G[o.gate].kind.c_str(),o.side,o.all);said.push_back(b);continue;}
   auto u=U.shut(sh),u0=U.shut(none);auto run=[&](const Cond&C,const vector<int>&f,const vector<char>&s){vector<char> r(C.nc,0);C.flood(f,s,r,q);return r;};
   auto ns=run(NS,fn,u),na=run(NA,fn,u),m=run(M,fm,u),m0=run(M,fm,u0),n0=run(NS,fn,u0);
   auto inM=[&](const Pl&p,const vector<char>&r){return(p.m>=0&&r[M.comp[p.m]])||(p.m2>=0&&r[M.comp[p.m2]]);};
   vector<int> lost,doubt;int both=0,never=0,nearN=0;string nl;float bx=0;for(size_t i=0;i<P.size();i++){auto&p=P[i];bool M1=inM(p,m),S=ns[NS.comp[p.n]],A=na[NA.comp[p.n]];both+=M1;if(M1)continue;bool open=inM(p,m0);if(!open&&(S||A)){never++;continue;}if(S)lost.push_back(i);else if(A)doubt.push_back(i);else if(o.side&&open){V x=NX[p.n];if(hypot(x.x-G[o.gate].at.x,x.y-G[o.gate].at.y)<60&&fabs(x.z-G[o.gate].at.z)<20)nearN++,nl+=" "+p.id;}}
   // ways back: from each lost place backwards to the first point the mod reaches
   string st,why;map<string,int> cause;float metres=0;int n=0;if(D.empty())D.assign(NX.size(),1e18f),B.assign(NX.size(),-1);
   vector<char> mm=m;
   // one search from all the mod reaches, over ground it does not reach, to every lost place
   auto ways=[&](const vector<int>&L,bool sure){if(L.empty())return;vector<int> tch;typedef pair<float,int> Q2;priority_queue<Q2,vector<Q2>,greater<>> h;auto in=[&](int w){return n2m[w]>=0&&m[M.comp[n2m[w]]];};auto&R=sure?ns:na;auto&C=sure?NS:NA;unordered_set<int> want;for(int i:L)want.insert(P[i].n);
    auto ed=[&](int k,float x){auto&e=NW[k];if(!R[C.comp[e.b]]||in(e.b)||u[nu[k]])return;bool ok=e.g=='P'||(e.one&&sureG(e.g));if(sure&&!ok)return;float y=x+e.cost+(ok?0:3000);if(y<D[e.b]){if(D[e.b]>1e17f)tch.push_back(e.b);D[e.b]=y;B[e.b]=k;h.push({y,e.b});}};
    for(size_t w=0;w<NX.size();w++)if(n2m[w]>=0&&in(w)&&R[C.comp[w]])for(int k=fh[w];k<fh[w+1];k++)ed(fi[k],0);
    while(!h.empty()&&!want.empty()){auto[x,w]=h.top();h.pop();if(x>D[w])continue;want.erase(w);for(int k=fh[w];k<fh[w+1];k++)ed(fi[k],x);}
    auto inn=[&](int w){return n2m[w]>=0&&mm[M.comp[n2m[w]]];};vector<pair<float,int>> ord;for(int i:L)ord.push_back({D[P[i].n],i});sort(ord.begin(),ord.end());
    for(auto&[dd,i]:ord){int w=P[i].n;if(B[w]<0){cause["far"]++;continue;}if(inM(P[i],mm))continue;vector<int> add,ks;while(B[w]>=0&&!inn(w)){ks.push_back(B[w]);w=NW[B[w]].a;}reverse(ks.begin(),ks.end());bool first=true;for(int k:ks){auto&e=NW[k];int a=n2m[e.a],b=n2m[e.b];string z="c";if(a>=0&&b>=0)for(int q=mh[a];q<mh[a+1];q++)if((int)MW[mi[q]].b==b){z=MW[mi[q]].marks&2?"o":"-";for(int x:U.l[mu[mi[q]]])if(sh[x>>1]&&!(x&1))z="a"+to_string(G[x>>1].id);}
      if(b>=0)add.push_back(b);cause[z.substr(0,1)]++;metres+=e.len;n++;char bf[400];V q1=NX[e.a],q2=NX[e.b];snprintf(bf,sizeof bf,"%ld\t%d\t%d\t%s\t%.2f\t%.2f\t%.2f\t%.2f\t%.2f\t%.2f\t%c%d\t%s\t%s\t%.120s\n",G[max(o.gate,0)].id,o.side,o.all,P[i].id.c_str(),q1.x,q1.y,q1.z,q2.x,q2.y,q2.z,e.g,e.one,z.c_str(),first?"first":".",sets[e.set].c_str());st+=bf;first=false;}
      if(P[i].m>=0)add.push_back(P[i].m);if(P[i].m2>=0)add.push_back(P[i].m2);M.flood(add,u,mm,q);}
    for(int w:tch)D[w]=1e18f,B[w]=-1;};
   ways(lost,true);ways(doubt,false);for(auto&[a,b]:cause)why+=a+":"+to_string(b)+" ";
   string ids;int k=0;for(int i:lost)if(k++<40)ids+=" "+P[i].id;ids+=" |";k=0;for(int i:doubt)if(k++<40)ids+=" "+P[i].id;
   ids+=" |"+nl;string gs;for(int g:o.g)gs+=(gs.empty()?"":",")+to_string(G[g].id);char b[600];snprintf(b,sizeof b,"%ld\t%s\t%d\t%d\t%zu\t%zu\t%d\t%.0f\t%d\t%d\t%d\t%.200s\t%s\t",o.gate<0?0:G[o.gate].id,o.gate<0?"-":G[o.gate].kind.c_str(),o.side,o.all,lost.size(),doubt.size(),n,metres,both,never,nearN,gs.c_str(),why.c_str());lock_guard<mutex> l(mu_);said.push_back(b+ids);if(said.size()%200==0)fprintf(stderr,"%zu of %zu (%lds)\n",said.size(),J.size(),time(0)-t0);if(!st.empty())steps.push_back(st);}});
 for(auto&t:th)t.join();ofstream h(out+".tsv");for(auto&s:said)h<<s<<'\n';ofstream s(out+".steps");for(auto&x:steps)s<<x;fprintf(stderr,"%zu runs done (%lds)\n",J.size(),time(0)-t0);}
