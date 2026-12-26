#!/bin/sh
# A bind chain that waits a fixed quarter megabyte between stages, however
# much the last stage copied, so a long list is copied again each time it grows.
set -e
line='                    wait = K_CHAIN_WAIT(kc);'
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 1 ] || {
  echo "the wait a stage sets moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                    wait = K_CHAIN_WAIT(kc);$/                    wait = K_DRIFT_MIN;/' src/runtime/effects.c
[ "$(grep -cF 'wait = K_CHAIN_WAIT(kc);' src/runtime/effects.c)" -eq 0 ]
