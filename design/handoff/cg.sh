# cg.sh <kanso...>: what a build's children cost, per process, both tiers; run anywhere
export S=/tmp/claude-0/s/681343996426/scratchpad
for k in $@; do B=$S/op/cgbox/$k; mkdir -p $B/pkg $B/link; cp $S/op/$k $B/kanso; cp -r $S/twofn/bench/codegen_corpus $B/pkg/
for l in libm.so libgcc.a libgcc_s.so libgcc_s.so.1 libc.so; do ln -sf $(clang -print-file-name=$l) $B/link/$l; done
E="env -i PATH=/usr/local/bin:/usr/bin:/bin KANSO_LTO_JOBS=1 KANSO_FIXED_TEMPS=1 KANSO_LINK_DIR=$B/link"
for t in dev release; do f=; [ $t = release ] && f=--release
 (cd $B; rm -f codegen_corpus*; $E ./kanso build pkg/codegen_corpus $f >/dev/null 2>&1; rm -f codegen_corpus*
 $E valgrind --tool=callgrind --toggle-collect='__libc_start_main*' --trace-children=yes --callgrind-out-file=$B/cg.$t.%p ./kanso build pkg/codegen_corpus $f >/dev/null 2>&1)
 s=0; for g in $B/cg.$t.*; do n=$(grep -o '^summary: [0-9]*' $g|tr -dc 0-9); c=$(sed -n 's/^cmd: *//p' $g|head -1); case "${c%% *}" in *kanso) x=own;; *) x=kid; s=$((s+n));; esac; echo "$k $t $x $n $(echo $c | awk '{n=split($1,p,"/"); print p[n], $NF}' | cut -c1-90)"; done; echo "$k $t SUM $s"; done; done
