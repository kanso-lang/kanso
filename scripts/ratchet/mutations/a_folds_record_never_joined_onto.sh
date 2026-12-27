#!/bin/sh
# A fold owns the record it carries, so a lambda that joins onto a string in it
# writes into that string. This mutation never looks inside the lambda, so each
# element copies the string. The output is the same; the mem vein pins it as
# `a_folds_record_grows_its_string_in_place`.
set -e
line='        if let Some(decl) = &folder.lambda {'
grep -qxF "$line" src/linear/builders.rs || {
  echo "the lambdas are walked elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if let Some(decl) = \&folder.lambda {$/        if let Some(decl) = folder.lambda.as_ref().filter(|_| false) {/' src/linear/builders.rs
if grep -qxF "$line" src/linear/builders.rs; then exit 1; fi
