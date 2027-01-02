#!/bin/sh
# A function handed to a group the program declares is followed there, and its
# parameters hold what its calls pass. This mutation gives up on every one, as
# inference did until 2026-12-26, so a decoder a list's reader is handed keeps
# its record on the heap for its direct callers too, and the mem golden's
# sh_rec goes from 512 to 3,200.
set -e
old='            match called_group(ctx, head, args.len(), env) {'
[ "$(grep -cxF "$old" src/infer.rs)" -eq 1 ] || {
  echo "eval_argument's match moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            match called_group(ctx, head, args\.len(), env) {$/            match called_group(ctx, head, args.len(), env).filter(|_| false) {/' src/infer.rs
if grep -qxF "$old" src/infer.rs; then exit 1; fi
