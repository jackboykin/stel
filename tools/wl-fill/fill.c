/* A wayland client that shows one fixed picture fullscreen from shared
 * memory and holds it for the seconds given: the left half one colour, the
 * right half another, and a square of a third in the middle. A compositor
 * that uploads, samples and composites it right shows exactly those
 * colours once it has drawn it (the frame callback, after which this
 * prints "shown"), so a screenshot then can be judged. The second form
 * judges a raw screenshot as kwin's ScreenShot2 writes one (its QImage
 * format number from the reply).
 *   wl-fill show [seconds]
 *   wl-fill judge <file> <width> <height> <stride> <format> */
#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>

#include "xdg-shell-client-protocol.h"

/* xrgb8888, as wl_shm lays it out in memory: b, g, r, x. */
enum { LEFT = 0x204080, RIGHT = 0xc06020, SQUARE = 0x30c050, SIDE = 200 };

static struct wl_compositor *compositor;
static struct wl_shm *shm;
static struct xdg_wm_base *wm;
static int width, height, configured;

static void global(void *data, struct wl_registry *r, uint32_t name, const char *iface,
                   uint32_t version) {
    (void)data, (void)version;
    if (!strcmp(iface, wl_compositor_interface.name))
        compositor = wl_registry_bind(r, name, &wl_compositor_interface, 4);
    else if (!strcmp(iface, wl_shm_interface.name))
        shm = wl_registry_bind(r, name, &wl_shm_interface, 1);
    else if (!strcmp(iface, xdg_wm_base_interface.name))
        wm = wl_registry_bind(r, name, &xdg_wm_base_interface, 1);
}

static void global_remove(void *data, struct wl_registry *r, uint32_t name) {
    (void)data, (void)r, (void)name;
}

static const struct wl_registry_listener registry_listener = {global, global_remove};

static void ping(void *data, struct xdg_wm_base *b, uint32_t serial) {
    (void)data;
    xdg_wm_base_pong(b, serial);
}

static const struct xdg_wm_base_listener wm_listener = {ping};

static void surface_configure(void *data, struct xdg_surface *s, uint32_t serial) {
    (void)data;
    xdg_surface_ack_configure(s, serial);
    configured = 1;
}

static const struct xdg_surface_listener surface_listener = {surface_configure};

static void toplevel_configure(void *data, struct xdg_toplevel *t, int32_t w, int32_t h,
                               struct wl_array *states) {
    (void)data, (void)t, (void)states;
    if (w > 0 && h > 0)
        width = w, height = h;
}

static void toplevel_close(void *data, struct xdg_toplevel *t) {
    (void)data, (void)t;
    exit(0);
}

static int presented;

static void frame_done(void *data, struct wl_callback *cb, uint32_t time) {
    (void)data, (void)time;
    wl_callback_destroy(cb);
    presented = 1;
}

static const struct wl_callback_listener frame_listener = {frame_done};

static const struct xdg_toplevel_listener toplevel_listener = {toplevel_configure,
                                                                toplevel_close};

static uint32_t want(int x, int y, int w, int h) {
    int in_square = abs(x - w / 2) < SIDE / 2 && abs(y - h / 2) < SIDE / 2;
    return in_square ? SQUARE : x < w / 2 ? LEFT : RIGHT;
}

/* The picture at the configured size, in a buffer of its own. */
static struct wl_buffer *picture(void) {
    int stride = width * 4, bytes = stride * height;
    int fd = memfd_create("wl-fill", MFD_CLOEXEC);
    if (fd < 0 || ftruncate(fd, bytes) < 0)
        return NULL;
    uint32_t *px = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (px == MAP_FAILED)
        return NULL;
    for (int y = 0; y < height; y++)
        for (int x = 0; x < width; x++)
            px[y * width + x] = want(x, y, width, height);
    munmap(px, bytes);
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, bytes);
    struct wl_buffer *b =
        wl_shm_pool_create_buffer(pool, 0, width, height, stride, WL_SHM_FORMAT_XRGB8888);
    wl_shm_pool_destroy(pool);
    close(fd);
    return b;
}

/* A screenshot's pixel as 0xrrggbb: QImage's 32-bit rgb formats (4, 5, 6)
 * are a native word 0xaarrggbb, its rgbx8888 and rgba8888 ones (16, 17,
 * 18) bytes in that order. */
static int pixel(const uint8_t *p, int format, uint32_t *rgb) {
    uint32_t w;
    memcpy(&w, p, 4);
    if (format >= 4 && format <= 6)
        *rgb = w & 0xffffff;
    else if (format >= 16 && format <= 18)
        *rgb = (uint32_t)p[0] << 16 | (uint32_t)p[1] << 8 | p[2];
    else
        return 0;
    return 1;
}

static int judge(int argc, char **argv) {
    if (argc != 7)
        return 2;
    int w = atoi(argv[3]), h = atoi(argv[4]), stride = atoi(argv[5]), format = atoi(argv[6]);
    FILE *f = fopen(argv[2], "rb");
    uint8_t *img = malloc((size_t)stride * h);
    if (!f || !img || fread(img, stride, h, f) != (size_t)h) {
        fprintf(stderr, "wl-fill: cannot read a %dx%d screenshot from %s\n", w, h, argv[2]);
        return 1;
    }
    long wrong = 0;
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++) {
            uint32_t got;
            if (!pixel(img + (size_t)y * stride + x * 4, format, &got)) {
                fprintf(stderr, "wl-fill: unknown screenshot format %d\n", format);
                return 1;
            }
            if (got != want(x, y, w, h) && wrong++ < 8)
                printf("wl-fill: (%d, %d) is %06x, not %06x\n", x, y, got, want(x, y, w, h));
        }
    printf("wl-fill: %ld of %d px differ\n", wrong, w * h);
    return wrong != 0;
}

int main(int argc, char **argv) {
    if (argc > 1 && !strcmp(argv[1], "judge"))
        return judge(argc, argv);
    if (argc < 2 || strcmp(argv[1], "show"))
        return 2;
    int seconds = argc > 2 ? atoi(argv[2]) : 10;
    struct wl_display *d = wl_display_connect(NULL);
    if (!d) {
        fprintf(stderr, "wl-fill: no wayland display\n");
        return 1;
    }
    wl_registry_add_listener(wl_display_get_registry(d), &registry_listener, NULL);
    wl_display_roundtrip(d);
    if (!compositor || !shm || !wm) {
        fprintf(stderr, "wl-fill: the compositor lacks wl_compositor, wl_shm or xdg_wm_base\n");
        return 1;
    }
    xdg_wm_base_add_listener(wm, &wm_listener, NULL);
    struct wl_surface *s = wl_compositor_create_surface(compositor);
    struct xdg_surface *xs = xdg_wm_base_get_xdg_surface(wm, s);
    xdg_surface_add_listener(xs, &surface_listener, NULL);
    struct xdg_toplevel *t = xdg_surface_get_toplevel(xs);
    xdg_toplevel_add_listener(t, &toplevel_listener, NULL);
    xdg_toplevel_set_fullscreen(t, NULL);
    wl_surface_commit(s);
    while (!configured || !width)
        if (wl_display_dispatch(d) < 0)
            return 1;
    struct wl_buffer *b = picture();
    if (!b) {
        fprintf(stderr, "wl-fill: no shared memory for %dx%d\n", width, height);
        return 1;
    }
    wl_surface_attach(s, b, 0, 0);
    wl_surface_damage_buffer(s, 0, 0, width, height);
    wl_callback_add_listener(wl_surface_frame(s), &frame_listener, NULL);
    wl_surface_commit(s);
    /* The frame callback comes once the compositor has drawn the picture. */
    while (!presented)
        if (wl_display_dispatch(d) < 0)
            return 1;
    printf("wl-fill: %dx%d shown\n", width, height);
    fflush(stdout);
    time_t end = time(NULL) + seconds;
    while (time(NULL) < end && wl_display_dispatch_pending(d) >= 0) {
        wl_display_flush(d);
        usleep(10000);
        wl_display_roundtrip(d);
    }
    return 0;
}
