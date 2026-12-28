# rows.py <job log, timestamps cut> <tree>: copy CI's rows into the goldens
import re,sys
log=open(sys.argv[1]).read(); root=sys.argv[2]
def row(name):
    m=re.findall(r'^'+name+r'[= ](\d+)$',log,re.M); return m[-1] if m else None
def put(f,names,sep):
    p=f'{root}/bench/{f}'; s=open(p).read(); o=s
    for n in names:
        v=row(n) if sep=='=' else (re.findall(r'^> '+n+r' (\d+)$',log,re.M) or [None])[-1]
        if v is None: continue
        s,k=re.subn(r'(?m)^'+n+re.escape(sep)+r'(\d+)$',lambda m:(print(f'{n} {m[1]} -> {v} ({int(v)-int(m[1]):+})') if m[1]!=v else None) or f'{n}{sep}{v}',s); assert k==1,n
    if s!=o: open(p,'w').write(s)
for f,n in [('codegen_instructions_dev_golden.txt',['codegen_instructions_dev']),('codegen_instructions_release_golden.txt',['codegen_instructions_release']),
  ('compile_instructions_golden.txt',['compile_instructions']),('emit_instructions_golden.txt',['emit_instructions']),('entry_instructions_golden.txt',['entry_instructions']),
  ('library_instructions_golden.txt',['library_instructions']),('interp_instructions_golden.txt',['interp_instructions']),('startup_instructions_golden.txt',['startup_instructions']),
  ('compile_allocs_golden.txt',['compile_allocs'])]:
    put(f,n,'=')
b=[l.split()[0] for l in open(root+'/bench/instructions_golden.txt') if l.strip() and l[0]!='#']
put('instructions_golden.txt',b,' ')
m=re.findall(r'left: "(browser_[^"]*)"',log)
if m:
    d=dict(x.split('=') for x in m[-1].split('\\n') if x)
    p=root+'/bench/browser_golden.txt'; s=open(p).read()
    for n,v in d.items():
        s=re.sub(r'(?m)^'+n+r'=(\d+)$',lambda q:(print(f'{n} {q[1]} -> {v} ({int(v)-int(q[1]):+})') if q[1]!=v else None) or f'{n}={v}',s)
    open(p,'w').write(s)
# the emitted-code and machine-code rows, and the interpreter's memory
put('interp_memory_golden.txt',['interp_allocs','interp_peak_bytes'],'=')
if row('compile_peak_bytes'): put('compile_memory_golden.txt',['compile_peak_bytes'],'=')
def section(name):
    m=re.findall(r'(?ms)^=== '+re.escape(name)+r'\n(.*?)(?=^===|^##)',log); return m[-1].split('\n') if m else []
for f,sec in [('emitted_golden.txt','emitted.txt'),('emitted_golden_others.txt','emitted_others.txt'),('text_golden.txt','text.txt')]:
    p=f'{root}/bench/{f}'; s=open(p).read(); o=s
    for l in section(sec):
        if not l.strip(): continue
        k=l.split('=')[0] if sec=='emitted.txt' else l.split()[0]
        pat=r'(?m)^'+k+(r'=\d+$' if sec=='emitted.txt' else r' .*$')
        n=re.findall(pat,s); assert len(n)==1,(f,l,n)
        if n[0]!=l: print(f,n[0],'->',l); s=re.sub(pat,l,s)
    if s!=o: open(p,'w').write(s)
