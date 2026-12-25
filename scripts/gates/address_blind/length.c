/* strlen for the counted runs, preloaded over libc's.

   glibc's __strlen_avx2 takes a longer branch when the string starts within
   32 bytes of a page end: an eight-byte name costs 20 instructions at page
   offset 64 and 29 at 4088, 22 where it only starts there. A check of an entry
   with derivations lists the directory beside it, and the disk's order decides
   which name lands at the end of a page. On 2026-12-25 the entry row read
   143,041,382 on one runner and 143,041,389 on another for one source, and the
   seven were all in this function.

   One byte a step costs a number of instructions that depends on the length
   alone, and reads nothing past the end. The strings are few and short: the
   entry row spends some 10,000 of its 143 million here. */
#include <stddef.h>

size_t strlen(const char *s) {
    size_t n = 0;
    while (s[n]) n++;
    return n;
}
