#ifndef GUARDRAILS_CONTRACT_H
#define GUARDRAILS_CONTRACT_H
#include <stdint.h>
#include <stddef.h>
typedef struct Record Record;
/* mode: 0 allocate; 1 reject; 2 allocate then panic; others reject.
   out is initialized to NULL before fallible work. Status: 0/1/2.
   A successful Record is Rust-owned; release exactly once with rails_free.
   All pointers must be live and properly aligned. NULL is accepted as documented.
   No concurrent reads/free; arbitrary, stale and double-freed pointers are invalid. */
int32_t rails_make(uint32_t mode, Record **out);
int32_t rails_read(const Record *record, uint32_t *out);
void rails_free(Record *record);
size_t rails_live(void);
#endif
