#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>
#include <fcntl.h>
int main(int c,char**v){pid_t p=vfork();if(!p){int f=open("/dev/null",O_WRONLY);dup2(f,1);execv(v[1],v+1);_exit(9);}int s;struct rusage r;wait4(p,&s,0,&r);printf("%.1fMB%s ",r.ru_maxrss/1024.0,s?"!":"");return 0;}
