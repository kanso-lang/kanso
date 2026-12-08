#!/bin/sh
# Turn a group value's err argument down before entering the group. An err
# an arm sees is one a rescue took out of its box (#2087), which travels as
# an err value, so that is the argument this answers with. An `(err _)` arm
# never sees it, and the micro corpus fixture answers the err where the
# interpreter answers "caught". The first shape of this tested the argument
# for a failure, which a rescued err no longer is, and the gate stayed green
# under it on main.
set -e
old='        return ((KValue(*)(KValue, KValue))r->fn)(a, b);'
[ "$(grep -cxF "$old" src/runtime/collections.c)" -eq 1 ]
sed -i.bak 's#^        return ((KValue(\*)(KValue, KValue))r->fn)(a, b);$#        if (a.tag == K_ERRV) return a;\n        return ((KValue(*)(KValue, KValue))r->fn)(a, b);#' src/runtime/collections.c
rm -f src/runtime/collections.c.bak
grep -qxF '        if (a.tag == K_ERRV) return a;' src/runtime/collections.c
