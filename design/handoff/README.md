# Tools from the cloud session

These lived in one container and are kept here so the next person or agent has
them. This branch is storage: it is not meant to merge. kanso's own scripts
stay in kanso, and some of these are Python.

The shell scripts read a scratch directory from `$S` and expect the kanso
binaries they compare to be in `$S/op` under short names. Read one before
running it and change the paths to yours.

- `loops/runst.py KANSO SEED COUNT ASAN_DIR` writes random programs whose loops
  print, keep, overwrite and drop values. It runs each one in the interpreter
  with `KANSO_COPY_WRITES=1`, which copies at every write, and compares that
  with a native build under AddressSanitizer, plain and with
  `-DKANSO_STRESS`. `genst.py` beside it writes the programs.
- `maps/run.py` does the same for maps that share storage.
- `asanb.sh RUNTIME_C OUT_DIR` builds the sanitizer objects both need.
- `ir.sh A B` compares two compilers' benchmarks by instructions executed.
- `rtir.sh TREE NAME BENCH...` measures a tree's C runtime without rebuilding
  the compiler.
- `cg.sh` measures what building costs, and `br2.sh` what the browser runs.
- `rows.py LOG TREE` copies the numbers CI measured out of the cost-goldens
  job's log into the golden files. Cut the timestamps off first with
  `cut -c30-`.
- `reslog.py` resolves a merge conflict in `design/compiler-log.md` by keeping
  both sides' entries. Run `scripts/archive_log.sh` after it.
- `rss.c` runs a program and prints its peak memory.
- `bench/refilled.kso` is the benchmark #2698 needs, and
  `bench/issue_2702.kso` is #2702's loop.
