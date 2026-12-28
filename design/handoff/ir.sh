# ir.sh <kanso...>: instructions per benchmark, tier release and runbench dev
cd $S/twofn; [ -e jsonbench.json ] || $S/op/pa15 run bench/make_jsonbench >/dev/null
for k in $@; do ( for b in $(sh scripts/gates/benchmarks.sh) ; do echo "$b"; done; echo runbench_dev ) | xargs -P 1 -I{} sh -c '
 b={}; r=--release; src=$b; [ $b = runbench_dev ] && { r=; src=runbench; }
 $S/op/'$k' build bench/$src $r >/dev/null 2>&1; mv $src '$k'_$b'; 
 for b in $(sh scripts/gates/benchmarks.sh) runbench_dev; do echo $b; done | xargs -P 4 -I{} sh -c 'valgrind --tool=callgrind --toggle-collect="__libc_start_main*" --callgrind-out-file=$S/op/cg.'$k'.{} ./'$k'_{} >/dev/null 2>$S/op/irr.'$k'.{}'; done
for b in $(sh scripts/gates/benchmarks.sh) runbench_dev; do echo "$b $(for k in $@; do grep -o 'I   refs:.*' $S/op/irr.$k.$b | tr -dc 0-9; echo; done | tr '\n' ' ')"; done | awk '{printf "%-14s %12d %12d %+.2f%%\n",$1,$2,$3,($3-$2)*100/$2}'
rm -f kmain_* pa[0-9][0-9]_* ow*_*
