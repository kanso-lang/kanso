# in a conflicted merge: the log is theirs, then the entries only ours has
import subprocess
def g(n,p):
    r=subprocess.run(['git','show',f':{n}:{p}'],capture_output=True,text=True)
    # an unconflicted path: read it from the merged side it came from
    side={2:'HEAD',3:'MERGE_HEAD'}[n]
    return r.stdout if r.returncode==0 else subprocess.check_output(['git','show',f'{side}:{p}'],text=True)
L='design/compiler-log.md'; A='design/log/compiler-log-archive.md'
def ents(s):
    i=s.index('\n## '); return ['## '+p for p in s[i+4:].split('\n## ')]
head=lambda e:e.split('\n')[0]
t=g(3,L); arc=g(3,A); have={head(e) for e in ents(t)}|{l for l in arc.split('\n') if l.startswith('## ')}
own=[e for e in ents(g(2,L)) if head(e) not in have]
oa=[e for e in ents(g(2,A)[-400000:]) if head(e) not in have]
print('own live',[head(e) for e in own]); print('own archived',[head(e) for e in oa])
open(L,'w').write(t.rstrip('\n')+'\n\n'+'\n\n'.join(e.strip('\n') for e in own)+'\n'); open(A,'w').write(arc)
