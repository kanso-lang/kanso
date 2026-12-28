import random
def fit(k):
    r=random.Random(k); out=['import "std/io"\n','fn or_map none\n  {}\n','fn or_map m\n  m\n']; calls=[]; kinds=[False]
    def key(r):
        n=r.choice([2,5,10,40,70,130,400,5000]); a=r.choice([1,3,7,11]);
        e=r.choice([f'(i * {a} % {n})',f'({n} - i * {a} % {n})',f'(i * i % {n})',f'(i / {r.choice([2,3])} % {n})'])
        s=r.choice(['i','i','s','b'])
        return e[1:-1] if s=='i' else f'"k{{{e[1:-1]}}}"' if s=='s' else f'4611686018427387904 * 3 + {e[1:-1]}'
    def val(r): return r.choice(['i','"v {i} is a value"','[i (i + 1)]','{ "a":i }','"{i}"'])
    for j in range(r.randint(1,4)):
        io=r.random()<.75; carried=r.random()<.4; n=r.choice([60,66,130,260,600,1100,2100])
        ks=[key(r) for _ in range(r.choice([1,1,2,3]))]
        lets=''; prev='m'; first='inner' if carried else 'm'; prev=first
        for q,kk in enumerate(ks):
            lets+=f'  k{q} = {kk}\n  v{q} = {val(r)}\n'
        for q in range(len(ks)):
            if q<len(ks)-1: lets+=f'  n{q} = put {prev} k{q} v{q}\n'; prev=f'n{q}'
            else: last=f'put {prev} k{q} v{q}'
        pre='  io/write ""\n' if io else ''
        out.append(f'fn f{j} m _ 0\n  m\n')
        look=r.random()<.25
        if carried:
            out.append(f'fn f{j} m i left\n{pre}  inner = or_map m[i % 3]\n{lets}  f{j} (put m (i % 3) ({last})) (i + 1) (left - 1)\n')
        elif look:
            out.append(f'fn f{j} m i left\n{pre}{lets}  seen = "{{m[k0]}}"\n  w = {last}\n  f{j} (put w "seen" seen) (i + 1) (left - 1)\n')
        else: out.append(f'fn f{j} m i left\n{pre}{lets}  f{j} ({last}) (i + 1) (left - 1)\n')
        start=r.choice(['{}','{}',f'm{j-1}' if j and not carried else '{}'])
        if start!='{}' and kinds[-1]: start='{}'
        kinds.append(carried)
        calls.append(f'  m{j} = f{j} {start} 1 {n}\n  print "{{length m{j}}} {{m{j}}}"\n')
        if start.startswith('m'): calls.append(f'  print "{{m{j-1}}}"\n')
    if not any('io/write' in o for o in out): out[0]=''; out=out[1:]
    return '\n'.join(out)+'\npub play =\n'+''.join(calls)
if __name__=='__main__': import sys; print(fit(int(sys.argv[1])),end='')
