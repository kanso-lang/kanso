# rtir.sh <src tree> <name> <bench...>: that tree's runtime under lo3's IR, instructions per benchmark, no rustc build
export S=/tmp/claude-0/s/681343996426/scratchpad; T=$1; k=$2; shift 2; cd $S/twofn; mkdir -p $S/op/rtir
clang -g -O2 -mssse3 -DKANSO_PRESERVE_NONE -Wno-everything -c $T/src/runtime.c -o $S/op/rtir/$k.o || exit 1
for b in $@; do [ -s $S/op/rtir/$b.ll ] || { $S/op/lo3 build bench/$b --release >/dev/null; mv $b.ll $S/op/rtir/; rm -f $b; }
 clang -O2 -no-pie -mssse3 -Wno-everything $S/op/rtir/$b.ll $S/op/rtir/$k.o -lm -o $S/op/rtir/$k.$b || exit 1
 echo "$k $b $(valgrind --tool=callgrind --toggle-collect="__libc_start_main*" --callgrind-out-file=$S/op/rtir/cg.$k.$b $S/op/rtir/$k.$b 2>&1 >/dev/null | grep -o 'refs:.*' | tr -dc 0-9)"; done
