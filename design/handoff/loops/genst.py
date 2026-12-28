# Programs whose loops keep nested state and write it in place, with loops
# inside loops, some below an io/write, and values filed whole into others.
import random
R=random
LAZY=[False]
class P: pass
def ty(d):
    if d==0: return R.choice(['i','s','s'])
    k=R.choice('lmmmr'); 
    return (k,ty(d-1))
def program(seed):
    R.seed(seed); LAZY[0]=R.random()<.4; st=P(); st.types=[]; st.fns={}; st.recs={}; st.n=0; st.heavy=0
    def rec(t):
        if t not in st.recs:
            st.recs[t]=f'rec{len(st.recs)}'; st.types.append(f'type {st.recs[t]}\n  a\n  n\n')
        return st.recs[t]
    def empty(t):
        if t=='i': return '0'
        if t=='s': return '""'
        if t[0]=='l': return '[]'
        if t[0]=='m': return '{}'
        return f'({rec(t)} {empty(t[1])} 0)'
    def at(t):
        n='at_'+name(t)
        if n not in st.fns: st.fns[n]=f'fn {n} none\n  {empty(t).strip("()") if t[0]=="r" else empty(t)}\n\nfn {n} v\n  v\n'
        return n
    def name(t): return t if isinstance(t,str) else t[0]+name(t[1])
    def fresh(t):
        if t=='i': return 'i'
        if t=='s': return R.choice((['z','z'] if LAZY[0] else [])+['"v{i}"','"item {i} of the lot, long enough"','w'])
        if t[0]=='l': return R.choice(['[]',f'[{" ".join(p(fresh(t[1])) for _ in range(R.randint(1,3)))}]'])
        if t[0]=='m': return '{}'
        return f'({rec(t)} {p(fresh(t[1]))} i)'
    def p(e):
        if ' ' not in e or e[0]+e[-1] in ('[]',) or (e[0]=='"' and e[-1]=='"' and e.count('"')==2): return e
        if e[0]=='(':
            d=0
            for j,c in enumerate(e):
                d+=(c=='(')-(c==')')
                if d==0: break
            if j==len(e)-1: return e
        return f'({e})'
    def upd(x,t,d=0):
        if t=='i': return R.choice([f'{x} + i',f'{x} + 1','i'])
        if t=='s': return R.choice([f'"{{{x}}}{{i % 10}}"',fresh('s'),fresh('s')])
        if R.random()<.3 and d<3: return helper(x,t)
        if t[0]=='l':
            if R.random()<.08: return f'if (length {p(x)} > {R.choice([5,20])}) {p(fresh(t))} (push {p(x)} {p(fresh(t[1]))})'
            return f'push {p(x)} {p(fresh(t[1]))}'
        if t[0]=='m':
            k=R.choice(['(i % 3)','(i % 7)','1','i','"k{i % 4}"','w'] if d else ['(i % 3)','(i % 7)','1','(i % 40)','"k{i % 4}"'])
            if R.random()<.07: return f'delete {p(x)} {k}'
            if R.random()<.25: return f'put {p(x)} {k} {p(fresh(t[1]))}'
            return f'put {p(x)} {k} {p(upd(f"({at(t[1])} {idx(x)}[{k}])",t[1],d+1))}'
        return f'{rec(t)} {p(upd(f"{x}.a",t[1],d+1))} ({x}.n + 1)'
    def idx(x): return x
    def body_lines(e):
        L=['  z = if (i % 3 == 0) "none" (waste (i + 1))'] if any(tok.strip('()[]')=='z' for tok in e.split()) else []
        return L+(['  w = '+R.choice(['"w{i}"','waste i'])] if ' w' in ' '+e.replace('(',' ').replace('[',' ') and any(tok.strip('()[]')=='w' for tok in e.split()) else [])
    def helper(x,t):
        n=f'h{st.n}'; st.n+=1; form=R.random()
        if form<.4:
            e=upd('v',t,2); L=body_lines(e)
            st.fns[n]=f'fn {n} v i\n'+'\n'.join(L+['  '+e])+'\n'; return f'{n} {p(x)} i'
        lap=R.choice([1,2,5,5,30] if st.heavy<2 else [1,2]); st.heavy+=1
        e=upd('v',t,2); L=body_lines(e)
        io=['  io/write ""'] if R.random()<0 else []
        st.fns[n]=f'fn {n} v _ 0\n  v\n\nfn {n} v i left\n'+'\n'.join(L+[f'  {n} {p(e)} (i + 1) (left - 1)'])+'\n'
        return f'{n} {p(x)} i {lap}'
    out=[]; plays=[]
    for g in range(R.randint(1,3)):
        t=ty(R.randint(1,3)); f=R.random()<.5
        io=R.random()<.65
        e=upd('s',t); L=body_lines(e); laps=R.choice([1,7,60,60,300]) if st.heavy<4 else R.choice([7,40])
        go=f'go{g}'; extra=''
        if R.random()<.4:
            q=f'n{g}'; 
            L=L+[f'  q = '+R.choice([f'length "{{s}}"' if laps<100 else 'i',f'length (text/replace "{{i}}abcabcabcabcabcabcabcabcabcabcabcabc" "a" "bbb")'])]; tot='(q + tot % 1000)'
        else: tot='tot'
        named=R.random()<.4
        if named: L=L+[f'  t = {e}']; e='t'
        w=['  io/write ""'] if io else []
        if io and R.random()<.3: w,L=[],L[:1]+['  io/write ""']+L[1:]
        if f:
            cut=R.choice([2,5,17]); what=R.choice([p(e),'s',p(e)]); filed=R.choice([f'push held {what}',f'push held {what}',f'put held (i % 6) {what}',f'put held "at" [{what}]'])
            h0='[]' if filed.startswith('push') else '{}'
            ps='held '; first=f'  return {go} {p(empty(t))} ({filed}) tot (i + 1) (left - 1) if i % {cut} == 0'
            step=f'  {go} {p(e)} held {tot} (i + 1) (left - 1)'
            end=f'  print "{{s}} {{held}} {{tot}}"' if io else '  "{s} {held} {tot}"'
            nil=f'{p(empty(t))} {h0} 0'
            lines=w+L+[first,step]
        else:
            step=f'  {go} {p(e)} {tot} (i + 1) (left - 1)'; ps=''
            end=f'  print "{{s}} {{tot}}"' if io else '  "{s} {tot}"'; nil=f'{p(empty(t))} 0'; lines=w+L+[step]
        st.fns[go]=f'fn {go} s {ps}tot _ 0\n{end}\n\nfn {go} s {ps}tot i left\n'+'\n'.join(lines)+'\n'
        plays.append(f'  {go} {nil} 1 {laps}' if io else f'  print ({go} {nil} 1 {laps})')
    body='\n'.join(st.fns.values())
    if 'waste ' in body: st.fns['waste']='fn waste i\n  text/replace "{i}abcabcabcabcabcabcabcabcabc" "a" "bbbbb"\n'
    body='\n'.join(st.fns.values())
    imp=''.join(f'import "std/{m}"\n' for m in ('io','text') if m+'/' in body)
    return (imp+'\n' if imp else '')+'\n'.join(st.types)+('\n' if st.types else '')+body+'\npub play =\n'+'\n'.join(plays)+'\n  print "end"\n'
import re
def tight(x):
    while True:
        y=re.sub(r'\(\(([^()]*)\)\)',r'(\1)',x)
        y=re.sub(r'(?m)^(  \w+ = )\(([^()]*)\)$',r'\1\2',y)
        if y==x: return x
        x=y
def fit(seed):
    for j in range(400):
        x=tight(program(seed*1000+j))
        if all(len(l)<=80 for l in x.split('\n')): return x
    return x
if __name__=='__main__':
    import sys; print(fit(int(sys.argv[1])))
