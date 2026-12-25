#!/bin/sh
# What a library function nobody reaches hands on says nothing about the
# program's call (#2631). This mutation takes the whole library's word, which
# joins the two, so `text/trim 5` passes beside `std/net/http`.
set -e
line='                Ok(_) if about_values => Err(refused),'
[ "$(grep -cxF "$line" src/lib/modules.rs)" -eq 1 ] || {
  echo "the unreached caller moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/Ok(_) if about_values => Err(refused),$/Ok(_) if about_values \&\& false => Err(refused),/' src/lib/modules.rs
if grep -qxF "$line" src/lib/modules.rs; then exit 1; fi
