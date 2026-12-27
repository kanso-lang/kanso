#!/bin/sh
# A call by a name that is both a declared type and a builtin is read as the
# builtin.
#
# Inference asks whether the program declares a type of the name before it asks
# what the builtin of that name takes. With a builtin's name left out of the
# first question, `run 1 2 3` over the file's own `type run` is refused because
# the builtin `run` takes a string first.
# a_type_named_like_a_builtin_is_the_files_own sees the refusal.
set -e
f=src/infer.rs
grep -q 'fn builtin_takes(' src/infer/builtins.rs
line='    if let Some(&idx) = may_be_type(&ctx.type_name_slots, name.as_str())'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the constructor's own reading moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if let Some(&idx) = may_be_type(&ctx.type_name_slots, name.as_str())$/    if let Some(\&idx) = (builtin_takes(name, 0).is_none() \&\& may_be_type(\&ctx.type_name_slots, name.as_str()))/' "$f"
grep -qF 'builtin_takes(name, 0).is_none() && may_be_type' "$f"
