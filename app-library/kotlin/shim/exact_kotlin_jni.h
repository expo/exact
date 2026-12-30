/* Internal C header for the Kotlin JNI shim (LLP 1279, step 1). */
#ifndef EXACT_KOTLIN_JNI_H
#define EXACT_KOTLIN_JNI_H

#include "exact_library.h"
#include <stddef.h>
#include <stdint.h>

typedef struct {
    double total;
    uint32_t active;
    uint32_t row;
} exact_kotlin_best;

/* Standard Exact library tables backed by Kotlin classes through JNI. */
const exact_library *exact_library_notes_kotlin(const exact_platform *platform);
const exact_library *exact_library_careless_kotlin(const exact_platform *platform);
const exact_library *exact_library_waiting_kotlin(const exact_platform *platform);

/* Direct-function timing variants for Requirement 4 & 11. */
int32_t kotlin_best_direct(const exact_view *table, exact_kotlin_best *out);
int32_t kotlin_best_reused(const exact_view *table, exact_kotlin_best *out);
int32_t kotlin_best_primitive(const exact_view *table, exact_kotlin_best *out);
double kotlin_best_noop(uint64_t a, int32_t b);
double kotlin_best_in_jvm(const exact_view *table, int32_t calls);

/* Test probes: global-ref balance, codec parity, Careless probes, fault recovery. */
int64_t kotlin_shim_open_global_refs(void);
int32_t kotlin_careless_take_read_at_close(void);
void kotlin_careless_reset_bg_status(void);
int32_t kotlin_careless_load_bg_status(void);
ptrdiff_t kotlin_value_roundtrip(
    const uint8_t *input, size_t input_len, uint8_t *out, size_t out_cap
);
ptrdiff_t kotlin_value_encode_sample(uint8_t *out, size_t out_cap);
int32_t kotlin_recover_faults(int32_t warmup_iterations);
int32_t kotlin_test_check_jni_bridge_private(void);
void *kotlin_test_get_java_vm(void);
void *kotlin_test_make_counting_loader(void);
int32_t kotlin_test_counting_loader_hits(void);
int32_t kotlin_test_open_mid_failure_closes(const exact_host *host);
int32_t kotlin_test_second_loader_registers_natives(
    const char *jar_path, const exact_host *host
);
#ifndef __ANDROID__
int32_t kotlin_create_jvm(const char *classpath, int32_t check_jni);
#endif

#endif
