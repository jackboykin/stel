/* Stand-ins for the parts of mesa's util that zink's pasted and generated
 * code calls, each doing what mesa's does for this use or less:
 *
 * - logging (mesa_loge, mesa_logw, mesa_logd, debug_printf) goes to
 *   probe_say, which prints the line and keeps the last one as the stop;
 * - allocation (MALLOC, FREE, ralloc_array, ralloc_strdup) is libc's and
 *   leaks, as the probe lives for one screen;
 * - locks are no-ops: the probe has one thread;
 * - util_dl_* is dlopen, as mesa's is on linux;
 * - debug_get_bool_option reads the environment, as mesa's does, but
 *   accepts only "1", "true" and "yes" as true.
 */

#ifndef PROBE_STUBS_H
#define PROBE_STUBS_H

#include <assert.h>
#include <dlfcn.h>
#include <errno.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void probe_say(const char *fmt, ...) __attribute__((format(printf, 1, 2)));
/* Where zink's generated code would stop at a missing required extension;
 * the probe goes on, to name every one. */
void probe_required_missed(void);

#define mesa_loge(...) probe_say(__VA_ARGS__)
#define mesa_logw(...) probe_say(__VA_ARGS__)
#define mesa_logd(...) probe_say(__VA_ARGS__)
#define debug_printf(...) probe_say(__VA_ARGS__)

#define MALLOC(s) malloc(s)
#define FREE(p) free(p)
#define ralloc_array(ctx, type, n) ((type *)calloc((n), sizeof(type)))
#define ralloc_strdup(ctx, s) strdup(s)

#define MIN2(a, b) ((a) < (b) ? (a) : (b))
#define MAX2(a, b) ((a) > (b) ? (a) : (b))
#define ARRAY_SIZE(a) (sizeof(a) / sizeof((a)[0]))
#define ALWAYS_INLINE inline __attribute__((always_inline))
#define likely(x) __builtin_expect(!!(x), 1)
#define unlikely(x) __builtin_expect(!!(x), 0)
#define UNUSED __attribute__((unused))
#define UNREACHABLE(s) __builtin_unreachable()

/* spirv's version word: major in bits 16-23, minor in bits 8-15. */
#define SPIRV_VERSION(major, minor) (((major) << 16) | ((minor) << 8))

typedef int simple_mtx_t;
#define SIMPLE_MTX_INITIALIZER 0
#define simple_mtx_lock(m) ((void)(m))
#define simple_mtx_unlock(m) ((void)(m))

struct util_dl_library;
static inline struct util_dl_library *util_dl_open(const char *path)
{
   return (struct util_dl_library *)dlopen(path, RTLD_LAZY | RTLD_LOCAL);
}
static inline void *util_dl_get_proc_address(struct util_dl_library *lib, const char *name)
{
   return dlsym((void *)lib, name);
}

static inline const char *util_get_process_name(void)
{
   return program_invocation_short_name;
}

static inline bool debug_get_bool_option(const char *name, bool dfault)
{
   const char *v = getenv(name);
   if (!v)
      return dfault;
   return !strcmp(v, "1") || !strcmp(v, "true") || !strcmp(v, "yes");
}

#endif
