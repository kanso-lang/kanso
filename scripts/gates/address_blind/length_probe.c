/* The self-test's length program. It takes the length of the same eight bytes
   at a page offset given on the command line, inside `probe` so callgrind
   counts that frame alone. libc's strlen costs more at 4088, where the string
   ends its page, than at 64; the preloaded one must cost the same at both. */
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>

size_t (*volatile len)(const char *) = strlen;

__attribute__((noinline)) size_t probe(const char *s) {
    return len(s);
}

int main(int argc, char **argv) {
    long off = argc > 1 ? atol(argv[1]) : 64;
    char *p = mmap(0, 8192, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    memset(p + off, 'x', 8);
    return probe(p + off) != 8;
}
