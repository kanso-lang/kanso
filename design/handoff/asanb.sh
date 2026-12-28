# asanb.sh <src/runtime.c> <outdir>
mkdir -p $2; for f in p n; do d=""; [ $f = p ] && d="-DKANSO_PRESERVE_NONE -fsanitize-address-use-after-return=never"; for st in "" -DKANSO_STRESS; do clang -O1 -g -fsanitize=address -mssse3 $d $st -c $1 -o $2/$f$st.o & done; done; wait
