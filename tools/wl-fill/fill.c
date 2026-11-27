/* A wayland client that shows one fixed picture fullscreen and holds it for
 * the seconds given: the left half one colour, the right half another, and
 * a square of a third in the middle. It shows it from shared memory, or
 * drawn with OpenGL ES through EGL, which under zink presents through the
 * Vulkan driver's swapchain. A compositor that composites it right shows
 * exactly those colours once it has drawn it (the frame callback, after
 * which this prints "shown"), so a screenshot then can be judged. The
 * second form judges a raw screenshot as kwin's ScreenShot2 writes one
 * (its QImage format number from the reply).
 *   wl-fill show <shm|egl> [seconds]
 *   wl-fill judge <file> <width> <height> <stride> <format> */
#define _GNU_SOURCE
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES2/gl2.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>
#include <wayland-egl.h>

#include "xdg-shell-client-protocol.h"

/* 0xrrggbb, which is xrgb8888 as wl_shm lays it out in memory: b, g, r, x. */
enum { LEFT = 0x204080, RIGHT = 0xc06020, SQUARE = 0x30c050, SIDE = 200 };

struct rect {
    int x, y, w, h;
    uint32_t rgb;
};

enum { RECTS = 3 };
static void picture(int w, int h, struct rect r[RECTS]) {
    r[0] = (struct rect){0, 0, w / 2, h, LEFT};
    r[1] = (struct rect){w / 2, 0, w - w / 2, h, RIGHT};
    r[2] = (struct rect){w / 2 - SIDE / 2, h / 2 - SIDE / 2, SIDE, SIDE, SQUARE};
}

static uint32_t want(int x, int y, int w, int h) {
    struct rect r[RECTS];
    picture(w, h, r);
    uint32_t rgb = 0;
    for (int i = 0; i < RECTS; i++)
        if (x >= r[i].x && x < r[i].x + r[i].w && y >= r[i].y && y < r[i].y + r[i].h)
            rgb = r[i].rgb;
    return rgb;
}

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

static int show_shm(struct wl_surface *s) {
    int stride = width * 4, bytes = stride * height;
    int fd = memfd_create("wl-fill", MFD_CLOEXEC);
    if (fd < 0 || ftruncate(fd, bytes) < 0)
        return 0;
    uint32_t *px = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (px == MAP_FAILED)
        return 0;
    for (int y = 0; y < height; y++)
        for (int x = 0; x < width; x++)
            px[y * width + x] = want(x, y, width, height);
    munmap(px, bytes);
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, bytes);
    struct wl_buffer *b =
        wl_shm_pool_create_buffer(pool, 0, width, height, stride, WL_SHM_FORMAT_XRGB8888);
    wl_shm_pool_destroy(pool);
    close(fd);
    wl_surface_attach(s, b, 0, 0);
    wl_surface_damage_buffer(s, 0, 0, width, height);
    wl_surface_commit(s);
    return 1;
}

static int show_egl(struct wl_display *d, struct wl_surface *s) {
    EGLDisplay e = eglGetPlatformDisplay(EGL_PLATFORM_WAYLAND_KHR, d, NULL);
    if (!eglInitialize(e, NULL, NULL) || !eglBindAPI(EGL_OPENGL_ES_API))
        return 0;
    const EGLint want_config[] = {EGL_SURFACE_TYPE,    EGL_WINDOW_BIT, EGL_RENDERABLE_TYPE,
                                  EGL_OPENGL_ES2_BIT,  EGL_RED_SIZE,   8,
                                  EGL_GREEN_SIZE,      8,              EGL_BLUE_SIZE,
                                  8,                   EGL_NONE};
    EGLConfig configs[64], config = NULL;
    EGLint n = 0;
    eglChooseConfig(e, want_config, configs, 64, &n);
    /* Exactly xrgb8888, as the picture is: deeper ones sort first, and
     * with no alpha the compositor reads none. */
    for (int i = 0; i < n && !config; i++) {
        EGLint r = 0, g = 0, b = 0, a = -1;
        eglGetConfigAttrib(e, configs[i], EGL_RED_SIZE, &r);
        eglGetConfigAttrib(e, configs[i], EGL_GREEN_SIZE, &g);
        eglGetConfigAttrib(e, configs[i], EGL_BLUE_SIZE, &b);
        eglGetConfigAttrib(e, configs[i], EGL_ALPHA_SIZE, &a);
        if (r == 8 && g == 8 && b == 8 && a == 0)
            config = configs[i];
    }
    if (!config)
        return 0;
    const EGLint es2[] = {EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE};
    EGLContext ctx = eglCreateContext(e, config, EGL_NO_CONTEXT, es2);
    struct wl_egl_window *win = wl_egl_window_create(s, width, height);
    EGLSurface surf = eglCreatePlatformWindowSurface(e, config, win, NULL);
    if (ctx == EGL_NO_CONTEXT || surf == EGL_NO_SURFACE || !eglMakeCurrent(e, surf, surf, ctx))
        return 0;
    struct rect r[RECTS];
    picture(width, height, r);
    glViewport(0, 0, width, height);
    glEnable(GL_SCISSOR_TEST);
    for (int i = 0; i < RECTS; i++) {
        /* GL counts rows from the bottom. */
        glScissor(r[i].x, height - r[i].y - r[i].h, r[i].w, r[i].h);
        glClearColor((r[i].rgb >> 16) / 255.0f, (r[i].rgb >> 8 & 0xff) / 255.0f,
                     (r[i].rgb & 0xff) / 255.0f, 1.0f);
        glClear(GL_COLOR_BUFFER_BIT);
    }
    if (glGetError() != GL_NO_ERROR)
        return 0;
    return eglSwapBuffers(e, surf);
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
    if (argc < 3 || strcmp(argv[1], "show") || (strcmp(argv[2], "shm") && strcmp(argv[2], "egl")))
        return 2;
    int egl = !strcmp(argv[2], "egl");
    int seconds = argc > 3 ? atoi(argv[3]) : 10;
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
    /* Asked before the commit that shows the picture, which is the next. */
    wl_callback_add_listener(wl_surface_frame(s), &frame_listener, NULL);
    if (!(egl ? show_egl(d, s) : show_shm(s))) {
        fprintf(stderr, "wl-fill: cannot show %dx%d through %s\n", width, height, argv[2]);
        return 1;
    }
    /* The frame callback comes once the compositor has drawn the picture. */
    while (!presented)
        if (wl_display_dispatch(d) < 0)
            return 1;
    printf("wl-fill: %dx%d shown through %s\n", width, height, argv[2]);
    fflush(stdout);
    time_t end = time(NULL) + seconds;
    while (time(NULL) < end && wl_display_dispatch_pending(d) >= 0) {
        wl_display_flush(d);
        usleep(10000);
        wl_display_roundtrip(d);
    }
    return 0;
}
