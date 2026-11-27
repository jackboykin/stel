/* Drive OpenGL ES 2 through mesa's EGL on the surfaceless platform and
 * judge what comes back: a clear, a triangle and a sampled texture drawn
 * into a framebuffer object and read back, then that target exported as a
 * dma-buf, imported again and sampled, as a compositor takes a client's
 * buffer. With MESA_LOADER_DRIVER_OVERRIDE=zink and stel's
 * icd as the only Vulkan driver, this is zink running on stel. */
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES2/gl2.h>
#include <GLES2/gl2ext.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

enum { W = 64, H = 64 };

static int failures;

static void check(int ok, const char *what) {
    printf("%s %s\n", ok ? "pass" : "FAIL", what);
    failures += !ok;
}

static GLuint shader(GLenum type, const char *src) {
    GLuint s = glCreateShader(type);
    glShaderSource(s, 1, &src, NULL);
    glCompileShader(s);
    GLint ok = 0;
    glGetShaderiv(s, GL_COMPILE_STATUS, &ok);
    if (!ok) {
        char log[1024] = "";
        glGetShaderInfoLog(s, sizeof log, NULL, log);
        printf("shader: %s\n", log);
    }
    return s;
}

static void read_px(unsigned char px[H][W][4]) {
    glReadPixels(0, 0, W, H, GL_RGBA, GL_UNSIGNED_BYTE, px);
}

static int near(const unsigned char *p, int r, int g, int b, int a) {
    int want[4] = {r, g, b, a};
    for (int i = 0; i < 4; i++)
        if (p[i] - want[i] > 2 || want[i] - p[i] > 2)
            return 0;
    return 1;
}

static int quadrants(unsigned char px[H][W][4], const char *name) {
    char what[128];
    snprintf(what, sizeof what, "%s: %d,%d,%d %d,%d,%d %d,%d,%d %d,%d,%d", name,
             px[16][16][0], px[16][16][1], px[16][16][2], px[16][48][0], px[16][48][1],
             px[16][48][2], px[48][16][0], px[48][16][1], px[48][16][2], px[48][48][0],
             px[48][48][1], px[48][48][2]);
    int ok = near(px[16][16], 255, 0, 0, 255) && near(px[16][48], 0, 255, 0, 255) &&
             near(px[48][16], 0, 0, 255, 255) && near(px[48][48], 255, 255, 255, 255);
    check(ok, what);
    return ok;
}

/* Export the texture `src` as a dma-buf, import that as a new texture, and
 * draw it with the bound program into a fresh target, which must read back
 * as the quadrants. */
static void dmabuf_roundtrip(EGLDisplay dpy, EGLContext ctx, GLuint src) {
    PFNEGLCREATEIMAGEKHRPROC create_image =
        (PFNEGLCREATEIMAGEKHRPROC)eglGetProcAddress("eglCreateImageKHR");
    PFNEGLEXPORTDMABUFIMAGEQUERYMESAPROC export_query =
        (PFNEGLEXPORTDMABUFIMAGEQUERYMESAPROC)eglGetProcAddress("eglExportDMABUFImageQueryMESA");
    PFNEGLEXPORTDMABUFIMAGEMESAPROC export_image =
        (PFNEGLEXPORTDMABUFIMAGEMESAPROC)eglGetProcAddress("eglExportDMABUFImageMESA");
    PFNGLEGLIMAGETARGETTEXTURE2DOESPROC target_texture =
        (PFNGLEGLIMAGETARGETTEXTURE2DOESPROC)eglGetProcAddress("glEGLImageTargetTexture2DOES");
    if (!create_image || !export_query || !export_image || !target_texture) {
        check(0, "dma-buf: egl image entry points");
        return;
    }
    EGLImageKHR out = create_image(dpy, ctx, EGL_GL_TEXTURE_2D_KHR,
                                   (EGLClientBuffer)(uintptr_t)src, NULL);
    int fourcc = 0, planes = 0, fd = -1;
    EGLint stride = 0, offset = 0;
    EGLuint64KHR modifier = 0;
    int exported = out != EGL_NO_IMAGE_KHR &&
                   export_query(dpy, out, &fourcc, &planes, &modifier) && planes == 1 &&
                   export_image(dpy, out, &fd, &stride, &offset) && fd >= 0;
    char what[160];
    snprintf(what, sizeof what, "dma-buf export: fourcc=%.4s planes=%d modifier=0x%llx stride=%d "
             "offset=%d (egl 0x%x)", (char *)&fourcc, planes, (unsigned long long)modifier, stride,
             offset, eglGetError());
    check(exported, what);
    if (!exported)
        return;
    const EGLint attrs[] = {
        EGL_WIDTH, W, EGL_HEIGHT, H, EGL_LINUX_DRM_FOURCC_EXT, fourcc,
        EGL_DMA_BUF_PLANE0_FD_EXT, fd, EGL_DMA_BUF_PLANE0_OFFSET_EXT, offset,
        EGL_DMA_BUF_PLANE0_PITCH_EXT, stride,
        EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT, (EGLint)(modifier & 0xffffffff),
        EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT, (EGLint)(modifier >> 32), EGL_NONE};
    EGLImageKHR in = create_image(dpy, EGL_NO_CONTEXT, EGL_LINUX_DMA_BUF_EXT, NULL, attrs);
    snprintf(what, sizeof what, "dma-buf import (egl 0x%x)", eglGetError());
    check(in != EGL_NO_IMAGE_KHR, what);
    if (in == EGL_NO_IMAGE_KHR)
        return;

    GLuint imported, target, fbo;
    glGenTextures(1, &imported);
    glBindTexture(GL_TEXTURE_2D, imported);
    target_texture(GL_TEXTURE_2D, in);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
    glGenTextures(1, &target);
    glBindTexture(GL_TEXTURE_2D, target);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, W, H, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
    glGenFramebuffers(1, &fbo);
    glBindFramebuffer(GL_FRAMEBUFFER, fbo);
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, target, 0);
    glBindTexture(GL_TEXTURE_2D, imported);
    glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
    static unsigned char px[H][W][4];
    read_px(px);
    quadrants(px, "dma-buf sampled");
}

int main(void) {
    PFNEGLGETPLATFORMDISPLAYEXTPROC get_display =
        (PFNEGLGETPLATFORMDISPLAYEXTPROC)eglGetProcAddress("eglGetPlatformDisplayEXT");
    if (!get_display) {
        printf("error: no eglGetPlatformDisplayEXT\n");
        return 1;
    }
    EGLDisplay dpy = get_display(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
    EGLint major = 0, minor = 0;
    if (!eglInitialize(dpy, &major, &minor)) {
        printf("error: eglInitialize 0x%x\n", eglGetError());
        return 1;
    }
    printf("egl %d.%d %s\n", major, minor, eglQueryString(dpy, EGL_VENDOR));
    eglBindAPI(EGL_OPENGL_ES_API);
    const EGLint attrs[] = {EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE};
    EGLContext ctx = eglCreateContext(dpy, EGL_NO_CONFIG_KHR, EGL_NO_CONTEXT, attrs);
    if (ctx == EGL_NO_CONTEXT || !eglMakeCurrent(dpy, EGL_NO_SURFACE, EGL_NO_SURFACE, ctx)) {
        printf("error: context 0x%x\n", eglGetError());
        return 1;
    }
    printf("renderer: %s\nversion: %s\n", glGetString(GL_RENDERER), glGetString(GL_VERSION));

    GLuint tex, fbo;
    glGenTextures(1, &tex);
    glBindTexture(GL_TEXTURE_2D, tex);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, W, H, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
    glGenFramebuffers(1, &fbo);
    glBindFramebuffer(GL_FRAMEBUFFER, fbo);
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex, 0);
    check(glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE, "framebuffer complete");
    glViewport(0, 0, W, H);

    static unsigned char px[H][W][4];
    char what[128];

    glClearColor(0.0f, 0.25f, 0.5f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    read_px(px);
    snprintf(what, sizeof what, "clear: px=%d,%d,%d,%d", px[5][5][0], px[5][5][1], px[5][5][2], px[5][5][3]);
    check(near(px[5][5], 0, 64, 128, 255), what);

    const char *vs = "attribute vec2 pos;\n"
                     "void main() { gl_Position = vec4(pos, 0.0, 1.0); }\n";
    const char *fs = "precision mediump float;\n"
                     "uniform vec4 color;\n"
                     "void main() { gl_FragColor = color; }\n";
    GLuint prog = glCreateProgram();
    glAttachShader(prog, shader(GL_VERTEX_SHADER, vs));
    glAttachShader(prog, shader(GL_FRAGMENT_SHADER, fs));
    glBindAttribLocation(prog, 0, "pos");
    glLinkProgram(prog);
    GLint linked = 0;
    glGetProgramiv(prog, GL_LINK_STATUS, &linked);
    if (!linked) {
        char log[1024] = "";
        glGetProgramInfoLog(prog, sizeof log, NULL, log);
        printf("link: %s\n", log);
    }
    check(linked, "program links");
    glUseProgram(prog);
    glUniform4f(glGetUniformLocation(prog, "color"), 1.0f, 0.5f, 0.25f, 1.0f);
    const float tri[] = {-0.75f, -0.75f, 0.75f, -0.75f, 0.0f, 0.75f};
    GLuint vbo;
    glGenBuffers(1, &vbo);
    glBindBuffer(GL_ARRAY_BUFFER, vbo);
    glBufferData(GL_ARRAY_BUFFER, sizeof tri, tri, GL_STATIC_DRAW);
    glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, 0, 0);
    glEnableVertexAttribArray(0);
    glDrawArrays(GL_TRIANGLES, 0, 3);
    read_px(px);
    snprintf(what, sizeof what, "triangle: mid=%d,%d,%d,%d corner=%d,%d,%d,%d",
             px[32][32][0], px[32][32][1], px[32][32][2], px[32][32][3],
             px[60][2][0], px[60][2][1], px[60][2][2], px[60][2][3]);
    check(near(px[32][32], 255, 128, 64, 255) && near(px[60][2], 0, 64, 128, 255), what);

    /* A 2x2 texture, nearest, over the whole target: each quadrant is one
     * texel, its first row at the bottom. */
    static const unsigned char texels[2][2][4] = {
        {{255, 0, 0, 255}, {0, 255, 0, 255}},
        {{0, 0, 255, 255}, {255, 255, 255, 255}},
    };
    GLuint tex2;
    glGenTextures(1, &tex2);
    glBindTexture(GL_TEXTURE_2D, tex2);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, 2, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, texels);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    const char *tvs = "attribute vec2 pos;\n"
                      "varying vec2 uv;\n"
                      "void main() { uv = pos * 0.5 + 0.5; gl_Position = vec4(pos, 0.0, 1.0); }\n";
    const char *tfs = "precision mediump float;\n"
                      "varying vec2 uv;\n"
                      "uniform sampler2D tex;\n"
                      "void main() { gl_FragColor = texture2D(tex, uv); }\n";
    GLuint tprog = glCreateProgram();
    glAttachShader(tprog, shader(GL_VERTEX_SHADER, tvs));
    glAttachShader(tprog, shader(GL_FRAGMENT_SHADER, tfs));
    glBindAttribLocation(tprog, 0, "pos");
    glLinkProgram(tprog);
    glUseProgram(tprog);
    glUniform1i(glGetUniformLocation(tprog, "tex"), 0);
    const float quad[] = {-1.0f, -1.0f, 1.0f, -1.0f, -1.0f, 1.0f, 1.0f, 1.0f};
    glBufferData(GL_ARRAY_BUFFER, sizeof quad, quad, GL_STATIC_DRAW);
    glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, 0, 0);
    glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
    read_px(px);
    quadrants(px, "texture");
    dmabuf_roundtrip(dpy, ctx, tex);

    eglMakeCurrent(dpy, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
    eglDestroyContext(dpy, ctx);
    eglTerminate(dpy);
    if (failures)
        printf("%d checks failed\n", failures);
    return failures != 0;
}
