#!/bin/sh
# Type a call to `math/round` by every caller's arguments and none of its own.
# `plus (math/round (length xs))` then inherits the none a float caller can be
# answered and is refused, and the error corpus goes red.
set -e
old='                Some(builtin) => ctx.returns[i] & builtin_answer(builtin, arg_sets),'
[ "$(grep -cxF "$old" src/infer.rs)" -eq 1 ]
sed -i.bak 's#^\( *\)Some(builtin) => ctx.returns\[i\] & builtin_answer(builtin, arg_sets),$#\1Some(_) => ctx.returns[i],#' src/infer.rs
rm -f src/infer.rs.bak
! grep -qxF "$old" src/infer.rs
