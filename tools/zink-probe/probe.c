/* The probe's driver: runs zink's screen creation, as pasted into
 * zink_pasted.c, step by step against whatever icd the loader finds, and
 * says where zink would stop.
 *
 * It holds what zink's callers hand it: no pipe_screen_config (so
 * driver_name_is_inferred is false and zink prints every message), no
 * ZINK_DEBUG flags, no renderonly device, and under --gbm the render node
 * zink_render_rdev would have read from the fd. Every step after a failed
 * one still runs unless it needs what the failed one makes, so all of
 * zink's objections are named; the verdict is the first.
 */

#include "vk_enum_to_str.h"
#include "zink_screen.h"

#include <unistd.h>

struct pipe_screen_config {
   bool driver_name_is_inferred;
};
struct renderonly;

uint32_t zink_debug;

static const struct pipe_screen_config *config;
static int64_t dev_major = -1, dev_minor = -1;
static uint64_t adapter_luid;
static struct renderonly *ro;

/* A drm render node: char major 226, minors from 128 (linux's drm core). */
#define RENDER_MAJOR 226
#define RENDER_MINOR 128

struct probe_stage {
   const char *name;
   const char *where;
   bool (*run)(struct zink_screen *screen);
   bool needed;
   bool after_device;
   bool gbm;
};

#define MAX_SAID 64
static char *said[MAX_SAID];
static unsigned said_count;
static bool probe_missed_required;

void probe_say(const char *fmt, ...)
{
   char buf[1024];
   va_list ap;
   va_start(ap, fmt);
   vsnprintf(buf, sizeof(buf), fmt, ap);
   va_end(ap);
   size_t n = strlen(buf);
   while (n && buf[n - 1] == '\n')
      buf[--n] = 0;
   if (said_count < MAX_SAID)
      said[said_count++] = strdup(buf);
}

void probe_required_missed(void)
{
   probe_missed_required = true;
}

/* zink's asserts abort a debug build and vanish from a release one; the
 * probe reports them and goes on, as a release build would. */
static void probe_assert(const char *expr, const char *file, int line)
{
   probe_say("assert (debug builds abort here): %s at %s:%d", expr, file, line);
}
#undef assert
#define assert(e) ((e) ? (void)0 : probe_assert(#e, __FILE__, __LINE__))

/* The generated zink_get_physical_device_info goes on past a missing
 * required extension (see probe_required_missed); it fails as zink's does. */
#define zink_get_physical_device_info(s) \
   (zink_get_physical_device_info(s) && !probe_missed_required)

#include "zink_pasted.c"

static FILE *err_log;

static void capture_stderr(void)
{
   fflush(stderr);
   err_log = tmpfile();
   if (err_log)
      dup2(fileno(err_log), STDERR_FILENO);
}

static void collect_stderr(void)
{
   char ln[1024];
   fflush(stderr);
   if (!err_log)
      return;
   /* fd 2 shares this file's offset: emptied and rewound, the next write
    * lands at the start again. */
   rewind(err_log);
   while (fgets(ln, sizeof(ln), err_log))
      probe_say("%s", ln);
   ftruncate(fileno(err_log), 0);
   rewind(err_log);
}

static void print_said(void)
{
   for (unsigned i = 0; i < said_count; i++) {
      printf("          %s\n", said[i]);
      free(said[i]);
   }
}

int main(int argc, char **argv)
{
   bool gbm = argc > 1 && !strcmp(argv[1], "--gbm");
   if (gbm) {
      dev_major = RENDER_MAJOR;
      dev_minor = RENDER_MINOR;
   }
   struct zink_screen *screen = calloc(1, sizeof(*screen));
   const char *stop = NULL, *stop_said = NULL;
   bool device_noted = false;
   capture_stderr();

   printf("zink's screen creation, %s path\n", gbm ? "gbm (drm fd)" : "no fd");
   if (gbm)
      printf("  ----  zink_render_rdev: not checked (the kernel host's); "
             "render node %d:%d taken as found\n", RENDER_MAJOR, RENDER_MINOR);
   for (unsigned i = 0; i < ARRAY_SIZE(probe_stages); i++) {
      const struct probe_stage *st = &probe_stages[i];
      if (st->gbm && !gbm)
         continue;
      if (st->after_device && !device_noted) {
         printf("  ----  vkCreateDevice and what needs the device: not checked (needs the card)\n");
         device_noted = true;
      }
      said_count = 0;
      bool ok = st->run(screen);
      collect_stderr();
      printf("  %s  %-36s %s\n", ok ? "pass" : "FAIL", st->name, st->where);
      if (!ok && !stop) {
         stop = st->name;
         stop_said = said_count ? strdup(said[0]) : "(zink said nothing)";
      }
      print_said();
      if (!ok && st->needed) {
         printf("  ----  the steps after this one need it\n");
         break;
      }
   }
   if (screen->pdev)
      printf("device: %s, Vulkan %u.%u, zink runs it as %u.%u\n",
             screen->info.props.deviceName,
             VK_VERSION_MAJOR(screen->info.props.apiVersion),
             VK_VERSION_MINOR(screen->info.props.apiVersion),
             VK_VERSION_MAJOR(screen->vk_version), VK_VERSION_MINOR(screen->vk_version));
   if (stop) {
      printf("verdict: zink stops at \"%s\": %s\n", stop, stop_said);
      return 1;
   }
   printf("verdict: zink creates a screen, up to the steps not checked\n");
   return 0;
}
