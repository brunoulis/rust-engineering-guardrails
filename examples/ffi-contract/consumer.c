#include "contract.h"
#include <stdio.h>
#define CHECK(expr) do { if (!(expr)) { fprintf(stderr, "contract failed at line %d: %s\n", __LINE__, #expr); return 1; } } while (0)

int main(void) {
    Record *owner = NULL;
    uint32_t value = 0;
    CHECK(rails_live() == 0);
    CHECK(rails_make(0, NULL) == 1);
    CHECK(rails_read(NULL, &value) == 1);
    rails_free(NULL);
    for (int i = 0; i < 1000; ++i) {
        CHECK(rails_make(0, &owner) == 0 && owner != NULL);
        CHECK(rails_live() == 1);
        CHECK(rails_read(owner, &value) == 0 && value == 42);
        CHECK(rails_read(owner, NULL) == 1);
        rails_free(owner);
        owner = NULL;
        CHECK(rails_live() == 0);
    }
    CHECK(rails_make(0, &owner) == 0);
    Record *saved = owner;
    /* A prepopulated output slot must be cleared even on error. The original
       owner is saved separately and still released by the caller. */
    CHECK(rails_make(1, &owner) == 1 && owner == NULL);
    rails_free(saved);
    CHECK(rails_make(2, &owner) == 2 && owner == NULL);
    CHECK(rails_live() == 0);
    CHECK(rails_make(99, &owner) == 1 && owner == NULL);
    CHECK(rails_make(0, &owner) == 0); /* process remains usable after panic */
    rails_free(owner);
    CHECK(rails_live() == 0);
    puts("C consumer: 1002 successful owners released; error and panic paths contained");
    return 0;
}
