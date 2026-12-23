// Usage: measure <path>...   Prints one line per path:
//   <private bytes>\t<allocated bytes>\t<newest mtime, epoch seconds>\t<unreadable entries>\t<path>
//
// APFS files can share blocks (clones), so `du` overstates what a delete frees.
//   private    blocks no other file shares: at least this much is freed
//   allocated  every block, like `du`: at most this much is freed
// Files cloned only from each other inside one folder count as shared, so the truth lies between.
#include <errno.h>
#include <fts.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/attr.h>
#include <sys/stat.h>
#include <unistd.h>

typedef struct { uint64_t ino; uint32_t links, seen; int64_t priv; } Link;
typedef struct { Link *slots; size_t cap, used; } Links;

static int64_t private_size(const char *path, int64_t fallback) {
  struct attrlist want = {.bitmapcount = ATTR_BIT_MAP_COUNT, .forkattr = ATTR_CMNEXT_PRIVATESIZE};
  struct __attribute__((packed)) { uint32_t length; int64_t size; } got = {0};
  if (getattrlist(path, &want, &got, sizeof got, FSOPT_NOFOLLOW | FSOPT_ATTR_CMN_EXTENDED) != 0) return fallback;
  return got.length >= sizeof got ? got.size : fallback;
}

static Link *find_link(Links *l, uint64_t ino) {
  if (l->used * 2 >= l->cap) {
    Links bigger = {calloc(l->cap ? l->cap * 2 : 1024, sizeof(Link)), l->cap ? l->cap * 2 : 1024, l->used};
    if (!bigger.slots) { perror("calloc"); exit(1); }
    for (size_t i = 0; i < l->cap; i++) {
      if (!l->slots[i].links) continue;
      size_t j = l->slots[i].ino * 11400714819323198485ull % bigger.cap;
      while (bigger.slots[j].links) j = (j + 1) % bigger.cap;
      bigger.slots[j] = l->slots[i];
    }
    free(l->slots);
    *l = bigger;
  }
  size_t i = ino * 11400714819323198485ull % l->cap;
  while (l->slots[i].links && l->slots[i].ino != ino) i = (i + 1) % l->cap;
  return &l->slots[i];
}

int main(int argc, char **argv) {
  for (int a = 1; a < argc; a++) {
    char *roots[] = {argv[a], NULL};
    int64_t priv = 0, allocated = 0, newest = 0, unreadable = 0;
    Links links = {0};
    FTS *walk = fts_open(roots, FTS_PHYSICAL | FTS_XDEV | FTS_NOCHDIR, NULL);
    if (!walk) { perror(argv[a]); return 1; }
    for (FTSENT *e; (e = fts_read(walk));) {
      if (e->fts_info == FTS_DNR || e->fts_info == FTS_ERR || e->fts_info == FTS_NS) { unreadable++; continue; }
      if (e->fts_info == FTS_DP) continue;
      struct stat *s = e->fts_statp;
      if (s->st_mtime > newest) newest = s->st_mtime;
      int64_t blocks = (int64_t)s->st_blocks * 512;
      if (e->fts_info != FTS_F || blocks == 0) { allocated += blocks; priv += blocks; continue; }
      if (s->st_nlink == 1) {
        allocated += blocks;
        priv += private_size(e->fts_accpath, blocks);
        continue;
      }
      Link *link = find_link(&links, s->st_ino);
      if (!link->links) {
        *link = (Link){s->st_ino, s->st_nlink, 0, private_size(e->fts_accpath, blocks)};
        links.used++;
        allocated += blocks;
      }
      // A hard-linked file is freed only when its last name goes.
      if (++link->seen == link->links) priv += link->priv;
    }
    if (errno) unreadable++;
    fts_close(walk);
    free(links.slots);
    printf("%lld\t%lld\t%lld\t%lld\t%s\n", priv, allocated, newest, unreadable, argv[a]);
    fflush(stdout);
  }
  return 0;
}
