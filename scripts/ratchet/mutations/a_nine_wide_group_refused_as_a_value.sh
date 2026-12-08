#!/bin/sh
# Refuse a group of more than eight parameters as a value, as native did until
# 2026-09-29. `g = f9` then fails to build where the interpreter runs it, a
# partial over f10 holding nine goes with it, and the micro corpus goes red.
set -e
old='                    && arities.iter().all(|&a| a >= 1 && self.simple_fn_value(name, a))'
[ "$(grep -cxF "$old" src/codegen/emit.rs)" -eq 1 ]
sed -i.bak 's#all(|\&a| a >= 1 \&\& self.simple_fn_value#all(|\&a| (1..=8).contains(\&a) \&\& self.simple_fn_value#' src/codegen/emit.rs
rm -f src/codegen/emit.rs.bak
! grep -qxF "$old" src/codegen/emit.rs
grep -qF '(1..=8).contains(&a) && self.simple_fn_value' src/codegen/emit.rs
