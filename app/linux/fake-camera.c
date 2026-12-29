/* A camera that does not exist, for tests: the left half of its picture is red, the right one blue, 30 times per second.
 *
 *   gcc -shared -fPIC -o /tmp/camera.so linux/fake-camera.c -ldl
 *   touch /dev/video7
 *   LD_PRELOAD=/tmp/camera.so DENKINK_FAKE_CAMERA=YUYV cargo test -p denkink-core -- --ignored a_camera_gives
 *
 * DENKINK_FAKE_CAMERA: NV12, YUYV or a file with a JPEG picture. It answers only what `core/src/face/camera_linux.rs` asks,
 * and like a real one it refuses a second app and hands out a buffer only after it was given back. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/videodev2.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

enum { W = 640, H = 480, SIZE = W * H * 2, COUNT = 4 };
static int device = -1, on, frame, queue[COUNT], waiting;
static __u32 pixels;
static unsigned char picture[SIZE];
static long used;

static void make(void) {
    const char *how = getenv("DENKINK_FAKE_CAMERA");
    how = how ? how : "YUYV";
    if (!strcmp(how, "YUYV")) {
        pixels = V4L2_PIX_FMT_YUYV, used = SIZE;
        for (int i = 0; i < W * H; i++) {
            int red = i % W < W / 2;
            picture[2 * i] = red ? 81 : 41;
            picture[2 * i + 1] = i % 2 ? (red ? 240 : 110) : (red ? 90 : 240);
        }
    } else if (!strcmp(how, "NV12")) {
        pixels = V4L2_PIX_FMT_NV12, used = W * H * 3 / 2;
        for (int i = 0; i < W * H; i++) picture[i] = i % W < W / 2 ? 81 : 41;
        for (int i = 0; i < W * H / 2; i++) {
            int red = i % W < W / 2;
            picture[W * H + i] = i % 2 ? (red ? 240 : 110) : (red ? 90 : 240);
        }
    } else {
        pixels = V4L2_PIX_FMT_MJPEG;
        FILE *f = fopen(how, "rb");
        used = f ? fread(picture, 1, SIZE, f) : 0;
        if (f) fclose(f);
    }
}

int open(const char *path, int flags, ...) {
    static int (*real)(const char *, int, ...);
    if (!real) real = dlsym(RTLD_NEXT, "open");
    va_list all;
    va_start(all, flags);
    int mode = va_arg(all, int);
    va_end(all);
    int fd = real(path, flags, mode);
    if (fd >= 0 && !strncmp(path, "/dev/video", 10)) {
        device = fd, on = 0, waiting = 0;
        if (ftruncate(fd, SIZE * COUNT)) perror("fake camera");
        make();
    }
    return fd;
}

int ioctl(int fd, unsigned long what, ...) {
    static int (*real)(int, unsigned long, ...);
    if (!real) real = dlsym(RTLD_NEXT, "ioctl");
    va_list all;
    va_start(all, what);
    void *with = va_arg(all, void *);
    va_end(all);
    if (fd != device || _IOC_TYPE(what) != 'V') return real(fd, what, with);
    switch ((unsigned)what) {
    case VIDIOC_QUERYCAP: {
        struct v4l2_capability *c = with;
        c->capabilities = V4L2_CAP_DEVICE_CAPS | V4L2_CAP_VIDEO_CAPTURE | V4L2_CAP_STREAMING;
        c->device_caps = V4L2_CAP_VIDEO_CAPTURE | V4L2_CAP_STREAMING;
        return 0;
    }
    case VIDIOC_ENUM_FMT: {
        struct v4l2_fmtdesc *f = with;
        if (f->index > 0) return errno = EINVAL, -1;
        return f->pixelformat = pixels, 0;
    }
    case VIDIOC_S_FMT: {
        struct v4l2_pix_format *p = &((struct v4l2_format *)with)->fmt.pix;
        p->width = W, p->height = H, p->pixelformat = pixels;
        p->bytesperline = pixels == V4L2_PIX_FMT_YUYV ? 2 * W : pixels == V4L2_PIX_FMT_NV12 ? W : 0;
        return p->sizeimage = SIZE, 0;
    }
    case VIDIOC_S_PARM: return errno = ENOTTY, -1;
    case VIDIOC_REQBUFS: return ((struct v4l2_requestbuffers *)with)->count = COUNT, 0;
    case VIDIOC_QUERYBUF: {
        struct v4l2_buffer *b = with;
        return b->length = SIZE, b->m.offset = b->index * SIZE, 0;
    }
    case VIDIOC_QBUF: {
        struct v4l2_buffer *b = with;
        for (int i = 0; i < waiting; i++)
            if (queue[i] == (int)b->index) return errno = EINVAL, -1;
        return queue[waiting++] = b->index, 0;
    }
    case VIDIOC_STREAMON: return on = 1, 0;
    case VIDIOC_STREAMOFF: return on = 0, 0;
    case VIDIOC_DQBUF: {
        struct v4l2_buffer *b = with;
        nanosleep(&(struct timespec){0, 33000000}, NULL);
        if (!on || !waiting) return errno = EAGAIN, -1;
        b->index = queue[0];
        memmove(queue, queue + 1, --waiting * sizeof *queue);
        /* Each tenth one is damaged, as after a bump on the plug. */
        b->flags = ++frame % 10 ? 0 : V4L2_BUF_FLAG_ERROR;
        b->bytesused = used;
        return pwrite(fd, picture, used, (off_t)b->index * SIZE) == used ? 0 : -1;
    }
    }
    return errno = ENOTTY, -1;
}
