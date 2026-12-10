#define _GNU_SOURCE
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <wayland-client.h>

static struct wl_shm *shm;

static void global(void *data, struct wl_registry *registry, uint32_t name,
                   const char *interface, uint32_t version) {
    (void)data; (void)version;
    if (strcmp(interface, wl_shm_interface.name) == 0)
        shm = wl_registry_bind(registry, name, &wl_shm_interface, 1);
}
static void removed(void *data, struct wl_registry *registry, uint32_t name) {
    (void)data; (void)registry; (void)name;
}
static const struct wl_registry_listener listener = {global, removed};

static struct wl_buffer *make_buffer(struct wl_display *display, unsigned char value) {
    unsigned char bytes[8192];
    memset(bytes, value, sizeof bytes);
    int fd = memfd_create("supra-transport-fixture", MFD_CLOEXEC);
    if (fd < 0) return NULL;
    size_t done = 0;
    while (done < sizeof bytes) {
        ssize_t n = write(fd, bytes + done, sizeof bytes - done);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) { close(fd); return NULL; }
        done += (size_t)n;
    }
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, sizeof bytes);
    close(fd); /* transport must own the actual received descriptor */
    if (!pool) return NULL;
    struct wl_buffer *buffer = wl_shm_pool_create_buffer(pool, 0, 64, 32, 256, WL_SHM_FORMAT_XRGB8888);
    wl_shm_pool_destroy(pool);
    if (!buffer || wl_display_roundtrip(display) < 0) return NULL;
    printf("READY %u %u\n", wl_proxy_get_id((struct wl_proxy *)buffer), value);
    fflush(stdout);
    return buffer;
}

int main(int argc, char **argv) {
    if (argc != 3) return 1;
    unsigned char value = (unsigned char)strtoul(argv[2], NULL, 10);
    struct wl_display *display = wl_display_connect(argv[1]);
    if (!display) return 2;
    struct wl_registry *registry = wl_display_get_registry(display);
    wl_registry_add_listener(registry, &listener, NULL);
    if (wl_display_roundtrip(display) < 0 || !shm) return 3;
    struct wl_buffer *buffer = make_buffer(display, value);
    if (!buffer) return 4;
    for (;;) {
        int command = getchar();
        if (command == 'n') {
            wl_buffer_destroy(buffer);
            if (wl_display_roundtrip(display) < 0) return 5;
            buffer = make_buffer(display, (unsigned char)(value + 1));
            if (!buffer) return 6;
        } else if (command == 'q') {
            wl_buffer_destroy(buffer);
            if (wl_display_roundtrip(display) < 0) return 7;
            wl_shm_destroy(shm);
            wl_registry_destroy(registry);
            wl_display_disconnect(display);
            return 0;
        } else if (command == 'x') {
            /* No protocol destroy: server must retire disconnected client. */
            wl_display_disconnect(display);
            return 0;
        } else if (command == EOF) {
            return 8;
        }
    }
}
