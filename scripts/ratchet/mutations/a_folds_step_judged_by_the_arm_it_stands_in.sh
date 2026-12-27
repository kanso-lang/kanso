#!/bin/sh
# A call inside a fold's step hands over what the step was given, so it is
# judged with the step as its function. This mutation judges it with the arm
# the fold stands in, where the step's record is nobody's parameter, so the
# helper it calls joins onto a copy.
set -e
line='                if let Some(folder) = self.folder_at(ctx, &args[2]) {'
[ "$(grep -cxF "$line" src/linear.rs)" -eq 1 ] || {
  echo "a fold's step is judged elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                if let Some(folder) = self.folder_at(ctx, &args\[2\]) {$/                if let Some(folder) = self.folder_at(ctx, \&args[0]) {/' src/linear.rs
if grep -qxF "$line" src/linear.rs; then exit 1; fi
