# runst.py <kanso> <seed> <n> <asan object dir>: native, ASan and ASan+stress against the copying interpreter
import sys,os,subprocess,collections
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import genst
K,seed,n,A=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),sys.argv[4]; base=os.environ['S']+f'/op/gg/st/{os.getpid()}'
src=[(k,genst.fit(k)) for k in range(seed,seed+n)]
def sh(c,d,t=60,**e):
    try: r=subprocess.run(c,cwd=d,env=dict(os.environ,**e),capture_output=True,timeout=t); return r.returncode,r.stdout,r.stderr.decode(errors='replace')
    except subprocess.TimeoutExpired: return 'timeout',b'',''
def go(j):
    k,s=j; d=f'{base}_{k}'; os.makedirs(d); open(d+'/lp.kso','w').write(s); open(d+'/main.kso','w').write('import "./lp"\n\nlp/play\n')
    c=sh([K,'run','main.kso','--interp'],d,KANSO_COPY_WRITES='1')
    if c[0]!=0: subprocess.run(['rm','-r',d]); return k,'ref',c[2].strip().split('\n')[0][:200]
    res=[]
    if sh([K,'build','main.kso'],d)[0]!=0: res.append('build')
    else:
        r=sh(['./main'],d)
        if r[:2]!=c[:2]: res.append(f'native {r[0]}')
        o='p' if 'preserve_nonecc' in open(d+'/main.ll').read() else 'n'
        for st in ('','-DKANSO_STRESS'):
            sh(['clang','-O0','-Wno-override-module','-fsanitize=address','-o','bin','main.ll',f'{A}/{o}{st}.o','-lm'],d)
            r=sh(['./bin'],d,ASAN_OPTIONS='detect_leaks=0')
            if r[:2]!=c[:2]: res.append(f'asan{st} {r[0]} '+' '.join(r[2].split('\n')[1:2])[:80])
    if not res: subprocess.run(['rm','-r',d])
    return k,('bad' if res else 'ok'),(d,res)
t=collections.Counter(); why=collections.Counter()
with ThreadPoolExecutor(4) as ex:
    for k,v,x in ex.map(go,src):
        t[v]+=1
        if v=='bad': print('BAD',k,*x,flush=True)
        if v=='ref': why[x]+=1
print(dict(t),why.most_common(6))
