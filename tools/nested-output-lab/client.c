/* Disposable Wayland output transport. Generated protocol bindings come
 * from the CI system package; no production code or dependencies imported. */
#define _GNU_SOURCE
#include <wayland-client.h>
#include "xdg-shell-client-protocol.h"
#include "keyboard_client.h"
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <fcntl.h>
#include <unistd.h>

#ifdef SUPRA_DYNAMIC_OUTPUT
enum { WIDTH = 96, HEIGHT = 32, MAX_HOST_FRAMES = 9, BYTES = WIDTH * HEIGHT * 4 };
#else
enum { WIDTH = 160, HEIGHT = 96, MAX_HOST_FRAMES = 4, BYTES = WIDTH * HEIGHT * 4 };
#endif
struct app {
    struct wl_display *display;
    struct wl_compositor *compositor;
    struct wl_shm *shm;
    struct xdg_wm_base *wm;
    struct wl_seat *seat;
    struct wl_pointer *pointer;
    struct wl_keyboard *keyboard;
    bool pointer_capability, keyboard_capability;
    struct wl_surface *outer_surface;
};
struct surface_state {
    bool configured, closed, frame;
};
struct image {
    struct wl_buffer *buffer;
    uint32_t *pixels;
    bool released;
};
static void check(bool ok, const char *message) {
    if (!ok) { fprintf(stderr, "%s\n", message); exit(EXIT_FAILURE); }
}
static void ping(void *data, struct xdg_wm_base *wm, uint32_t serial) {
    (void)data; xdg_wm_base_pong(wm, serial);
}
static const struct xdg_wm_base_listener wm_listener = {.ping = ping};
static void seat_caps(void *data,struct wl_seat *seat,uint32_t caps) {
    (void)seat;struct app *a=data;
    a->pointer_capability=(caps&WL_SEAT_CAPABILITY_POINTER)!=0;
    a->keyboard_capability=(caps&WL_SEAT_CAPABILITY_KEYBOARD)!=0;
}
static const struct wl_seat_listener seat_listener={.capabilities=seat_caps};
static void ptr_enter(void *data,struct wl_pointer *p,uint32_t serial,struct wl_surface *s,wl_fixed_t x,wl_fixed_t y) {
    struct app *a=data;
    if(getenv("SUPRA_HOST_POINTER_BRIDGE")){
        check(s==a->outer_surface,"outer pointer entered unexpected surface");
        wl_pointer_set_cursor(p,serial,NULL,0,0);
        fprintf(stderr,"SUPRA_HOST_POINTER E %d %d\n",wl_fixed_to_int(x),wl_fixed_to_int(y));
    }
}
static void ptr_leave(void *data,struct wl_pointer *p,uint32_t serial,struct wl_surface *s) {
    (void)p;(void)serial;struct app *a=data;
    if(getenv("SUPRA_HOST_POINTER_BRIDGE")){
        check(s==a->outer_surface,"outer pointer left unexpected surface");
        fputs("SUPRA_HOST_POINTER L\n",stderr);
    }
}
static void ptr_motion(void *data,struct wl_pointer *p,uint32_t time,wl_fixed_t x,wl_fixed_t y) {
    (void)data;(void)p;(void)time;
    if(getenv("SUPRA_HOST_POINTER_BRIDGE"))
        fprintf(stderr,"SUPRA_HOST_POINTER M %d %d\n",wl_fixed_to_int(x),wl_fixed_to_int(y));
}
static void ptr_button(void *data,struct wl_pointer *p,uint32_t serial,uint32_t time,uint32_t button,uint32_t state) {
    (void)data;(void)p;(void)serial;(void)time;
    if(getenv("SUPRA_HOST_POINTER_BRIDGE"))
        fprintf(stderr,"SUPRA_HOST_POINTER B %u %u\n",button,state);
}
static void ptr_axis(void *data,struct wl_pointer *p,uint32_t time,uint32_t axis,wl_fixed_t value) {
    (void)data;(void)p;(void)time;(void)axis;(void)value;
}
static const struct wl_pointer_listener pointer_listener={.enter=ptr_enter,.leave=ptr_leave,.motion=ptr_motion,.button=ptr_button,.axis=ptr_axis};
static void global(void *data, struct wl_registry *registry, uint32_t name, const char *interface, uint32_t version) {
    struct app *a = data;
    (void)version;
    if (!strcmp(interface, "wl_compositor") && !a->compositor)
        a->compositor = wl_registry_bind(registry, name, &wl_compositor_interface, 1);
    else if (!strcmp(interface, "wl_shm") && !a->shm)
        a->shm = wl_registry_bind(registry, name, &wl_shm_interface, 1);
    else if (!strcmp(interface,"wl_seat") && !a->seat && (getenv("SUPRA_SERVER_POINTER")||getenv("SUPRA_SERVER_KEYBOARD"))) {
        a->seat=wl_registry_bind(registry,name,&wl_seat_interface,1);
        wl_seat_add_listener(a->seat,&seat_listener,a);
    } else if (!strcmp(interface, "xdg_wm_base") && !a->wm) {
        a->wm = wl_registry_bind(registry, name, &xdg_wm_base_interface, 1);
        xdg_wm_base_add_listener(a->wm, &wm_listener, a);
    }
}
static void removed(void *data, struct wl_registry *registry, uint32_t name) {
    (void)data; (void)registry; (void)name;
}
static const struct wl_registry_listener registry_listener = {.global = global, .global_remove = removed};
static void configured(void *data, struct xdg_surface *surface, uint32_t serial) {
    struct surface_state *s = data;
    xdg_surface_ack_configure(surface, serial);
    s->configured = true;
}
static const struct xdg_surface_listener surface_listener = {.configure = configured};
static void toplevel_configure(void *data, struct xdg_toplevel *top, int32_t w, int32_t h, struct wl_array *states) {
    (void)data; (void)top; (void)w; (void)h; (void)states;
}
static void closed(void *data, struct xdg_toplevel *top) {
    (void)top; ((struct surface_state *)data)->closed = true;
}
static const struct xdg_toplevel_listener top_listener = {.configure = toplevel_configure, .close = closed};
static void done(void *data, struct wl_callback *cb, uint32_t time) {
    (void)time; ((struct surface_state *)data)->frame = true; wl_callback_destroy(cb);
}
static const struct wl_callback_listener frame_listener = {.done = done};
static void released(void *data, struct wl_buffer *buffer) {
    (void)buffer; ((struct image *)data)->released = true;
}
static const struct wl_buffer_listener buffer_listener = {.release = released};
static void pump(struct app *a,struct surface_state *s) {
    check(!s->closed && wl_display_dispatch(a->display) >= 0, "Wayland disconnected or closed");
}
static void fill(struct image *image) {
    uint8_t rgba[BYTES];
    check(fread(rgba, 1, sizeof rgba, stdin) == sizeof rgba, "Incomplete renderer frame");
    for (size_t n = 0; n < WIDTH * HEIGHT; ++n) {
        const uint8_t *p = &rgba[n*4];
        check(p[3] == 255, "Nonopaque composed output");
        image->pixels[n] = 0xff000000u | ((uint32_t)p[0] << 16) | ((uint32_t)p[1] << 8) | p[2];
    }
}
static void prepare(struct app *a, struct image *image) {
    bool retained=getenv("SUPRA_SERVER_RETAINED_SHM")!=NULL;
    int fd = memfd_create("supra-nested-output", MFD_CLOEXEC|(retained?MFD_ALLOW_SEALING:0));
    check(fd >= 0 && ftruncate(fd, BYTES) == 0, "Cannot allocate shared frame");
    if (retained) {
        int seals=F_SEAL_SHRINK|F_SEAL_GROW|F_SEAL_SEAL;
        check(fcntl(fd,F_ADD_SEALS,seals)==0&&fcntl(fd,F_GET_SEALS)==seals,"size seal");
    }
    image->pixels = mmap(NULL, BYTES, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    check(image->pixels != MAP_FAILED, "Cannot map frame");
    fill(image);
    struct wl_shm_pool *pool = wl_shm_create_pool(a->shm, fd, BYTES);
    close(fd);
    check(pool != NULL, "Cannot create pool");
    image->buffer = wl_shm_pool_create_buffer(pool, 0, WIDTH, HEIGHT, WIDTH*4, WL_SHM_FORMAT_XRGB8888);
    wl_shm_pool_destroy(pool);
    check(image->buffer != NULL, "Cannot create buffer");
    wl_buffer_add_listener(image->buffer, &buffer_listener, image);
}
/* Independent toplevel callback state, shared display/global proxies. */
struct lab_window {
    struct surface_state state;
    struct wl_surface *surface;
    struct xdg_surface *xdg;
    struct xdg_toplevel *top;
    struct image images[2];
    unsigned frames;
};
static void lab_open(struct app *a,struct lab_window *w) {
    w->surface=wl_compositor_create_surface(a->compositor);
    w->xdg=xdg_wm_base_get_xdg_surface(a->wm,w->surface);
    w->top=xdg_surface_get_toplevel(w->xdg);
    xdg_surface_add_listener(w->xdg,&surface_listener,&w->state);
    xdg_toplevel_add_listener(w->top,&top_listener,&w->state);
    wl_surface_commit(w->surface);
    while (!w->state.configured) pump(a,&w->state);
}
static void lab_draw_prepared(struct app *a,struct lab_window *w,unsigned slot) {
    check(w->frames<2,"too many fixture frames");
    struct image *image=&w->images[w->frames];
    check(image->buffer!=NULL,"missing prepared frame");
    w->state.frame=false;
    struct wl_callback *cb=wl_surface_frame(w->surface);
    wl_callback_add_listener(cb,&frame_listener,&w->state);
    wl_surface_attach(w->surface,image->buffer,0,0);
    wl_surface_damage(w->surface,0,0,WIDTH,HEIGHT);
    wl_surface_commit(w->surface);
    while (!w->state.frame) pump(a,&w->state);
    if (getenv("SUPRA_SERVER_MULTISURFACE_SEAT")||getenv("SUPRA_SERVER_ASYNC_BUFFERS"))
        check(wl_display_roundtrip(a->display)>=0,"surface event drain");
    if (getenv("SUPRA_SERVER_ASYNC_BUFFERS")) {
        bool expected_release=slot==1&&w->frames==1;
        check(image->released==expected_release,"unexpected asynchronous release timing");
    }
    printf("SURFACE %u FRAME %u\n",slot,++w->frames);fflush(stdout);
}
static void lab_draw(struct app *a,struct lab_window *w,unsigned slot) {
    check(w->frames<2,"too many fixture frames");
    prepare(a,&w->images[w->frames]);
    lab_draw_prepared(a,w,slot);
}
static void shared_prepare(struct app *a,struct lab_window *first,struct lab_window *second) {
    int fd=memfd_create("supra-shared-backing",MFD_CLOEXEC);
    check(fd>=0&&ftruncate(fd,BYTES)==0,"shared backing allocation");
    struct wl_shm_pool *pool=wl_shm_create_pool(a->shm,fd,BYTES);
    check(pool!=NULL,"shared pool");
    struct image *views[]={&first->images[0],&second->images[0],&first->images[1]};
    for (size_t n=0;n<sizeof views/sizeof views[0];++n) {
        struct image *image=views[n];
        image->pixels=mmap(NULL,BYTES,PROT_READ|PROT_WRITE,MAP_SHARED,fd,0);
        check(image->pixels!=MAP_FAILED,"shared view");
        image->buffer=wl_shm_pool_create_buffer(pool,0,WIDTH,HEIGHT,WIDTH*4,WL_SHM_FORMAT_XRGB8888);
        check(image->buffer!=NULL,"shared buffer proxy");
        wl_buffer_add_listener(image->buffer,&buffer_listener,image);
    }
    wl_shm_pool_destroy(pool);
    close(fd);
    fill(&first->images[0]);
}
static void lab_close(struct app *a,struct lab_window *w) {
    check(w->frames==2,"incomplete surface frames");
    wl_surface_attach(w->surface,NULL,0,0);
    wl_surface_commit(w->surface);
    if (getenv("SUPRA_SERVER_MULTISURFACE_SEAT"))
        check(wl_display_roundtrip(a->display)>=0,"unmap input drain before role destruction");
    for (unsigned n=0;n<w->frames;++n) {
        if (getenv("SUPRA_SERVER_ASYNC_BUFFERS")&&n==0)
            check(!w->images[n].released,"first buffer released before destruction");
        else while (!w->images[n].released) pump(a,&w->state);
        wl_buffer_destroy(w->images[n].buffer);
        munmap(w->images[n].pixels,BYTES);
    }
    xdg_toplevel_destroy(w->top);
    xdg_surface_destroy(w->xdg);
    wl_surface_destroy(w->surface);
    check(wl_display_roundtrip(a->display)>=0,"surface retirement roundtrip");
    puts("SURFACE 1 RETIRED");fflush(stdout);
}
static void multi_surface_fixture(struct app *a) {
    struct lab_window first={0},second={0},replacement={0};
    bool shared=getenv("SUPRA_SERVER_SHARED_SHM")!=NULL;
    if (shared) shared_prepare(a,&first,&second);
    lab_open(a,&first);
    if (shared) lab_draw_prepared(a,&first,1); else lab_draw(a,&first,1);
    check(fgetc(stdin)=='A',"first acknowledgement");
    lab_open(a,&second);
    if (shared) lab_draw_prepared(a,&second,2); else lab_draw(a,&second,2);
    check(fgetc(stdin)=='A',"second acknowledgement");
    if (shared) {
        // Three distinct wl_buffers, same storage. Do not modify the bytes
        // until both previously committed objects have actually released.
        while (!first.images[0].released||!second.images[0].released) pump(a,&first.state);
        fill(&first.images[1]);
        check(!memcmp(first.images[1].pixels,second.images[0].pixels,BYTES),"not shared memory");
        lab_draw_prepared(a,&first,1);
    } else lab_draw(a,&first,1);
    check(fgetc(stdin)=='A',"first retirement acknowledgement");
    if (getenv("SUPRA_SERVER_ASYNC_BUFFERS"))
        check(second.images[0].released&&!first.images[0].released,"out-of-order release not observed");
    if (shared) {
        check(second.images[0].released,"destroy before release");
        wl_buffer_destroy(second.images[0].buffer);
        second.images[0].buffer=NULL;
        munmap(second.images[0].pixels,BYTES);
        check(wl_display_roundtrip(a->display)>=0,"buffer retirement roundtrip");
    }
    lab_close(a,&first);
    check(fgetc(stdin)=='A',"replacement acknowledgement");
    lab_open(a,&replacement);lab_draw(a,&replacement,3);
    check(fgetc(stdin)=='A',"replacement frame acknowledgement");
    lab_draw(a,&second,2);
    // Parent kills this controlled child with two mapped toplevels.
    check(fgetc(stdin)==EOF,"unexpected multisurface continuation");
    check(false,"mandatory interruption did not occur");
}

int main(void) {
    struct app a = {0};
    struct surface_state s = {0};
    struct image images[MAX_HOST_FRAMES] = {0};
    const char *count = getenv("SUPRA_HOST_FRAME_COUNT");
#ifdef SUPRA_DYNAMIC_OUTPUT
    check(count && (!strcmp(count,"7")||!strcmp(count,"8")||!strcmp(count,"9")), "Invalid dynamic output frame count");
    const unsigned frames = !strcmp(count,"9")?9u:!strcmp(count,"8")?8u:7u;
#else
    check(!count || !strcmp(count,"2") || !strcmp(count,"4"), "Invalid lab frame count");
    const unsigned frames = count && !strcmp(count,"4") ? 4u : 2u;
#endif
    const bool remap = getenv("SUPRA_SERVER_LIFECYCLE") != NULL;
    check(!remap || frames == 2, "Incompatible remap mode");
    a.display = wl_display_connect(NULL);
    check(a.display != NULL, "Cannot connect to private compositor");
    struct wl_registry *registry = wl_display_get_registry(a.display);
    wl_registry_add_listener(registry, &registry_listener, &a);
    check(wl_display_roundtrip(a.display) >= 0 && a.compositor && a.shm && a.wm, "Missing globals");
    if (getenv("SUPRA_SERVER_POINTER")) {
        check(a.seat && wl_display_roundtrip(a.display)>=0 && a.pointer_capability,"Missing private pointer seat");
        a.pointer=wl_seat_get_pointer(a.seat);
        check(a.pointer!=NULL,"Missing pointer");
        wl_pointer_add_listener(a.pointer,&pointer_listener,&a);
    }
    if (getenv("SUPRA_SERVER_KEYBOARD")) {
        check(a.seat&&wl_display_roundtrip(a.display)>=0&&a.keyboard_capability,"Missing private keyboard seat");
        a.keyboard=keyboard_client_bind(a.seat);
        check(a.keyboard!=NULL,"Missing keyboard");
        check(wl_display_roundtrip(a.display)>=0,"Keyboard keymap roundtrip");
    }
    if (getenv("SUPRA_SERVER_MULTISURFACE")) multi_surface_fixture(&a);
    struct wl_surface *surface = wl_compositor_create_surface(a.compositor);
    a.outer_surface=surface;
    struct xdg_surface *xdg = xdg_wm_base_get_xdg_surface(a.wm, surface);
    struct xdg_toplevel *top = xdg_surface_get_toplevel(xdg);
    xdg_surface_add_listener(xdg, &surface_listener, &s);
    xdg_toplevel_add_listener(top, &top_listener, &s);
    xdg_toplevel_set_title(top, "SupraDesktop optical output lab");
    wl_surface_commit(surface);
    while (!s.configured) pump(&a,&s);
    for (unsigned n = 0; n < frames; ++n) {
        struct image *image = &images[remap ? 0 : n];
        if (remap && n == 1) {
            check(image->released, "Cannot reuse unreleased buffer");
            image->released = false;
            fill(image);
        } else {
            prepare(&a, image);
        }
        s.frame = false;
        struct wl_callback *callback = wl_surface_frame(surface);
        wl_callback_add_listener(callback, &frame_listener, &s);
        wl_surface_attach(surface, image->buffer, 0, 0);
        wl_surface_damage(surface, 0, 0, WIDTH, HEIGHT);
        wl_surface_commit(surface);
        while (!s.frame) pump(&a,&s);
        printf("FRAME %u\n", n+1); fflush(stdout);
        /* Hold the mapped frame until parent acknowledges; in the readback
         * job the independent host capture must finish before this byte. */
        int command=fgetc(stdin);
        while (command=='P' && (a.pointer||a.keyboard)) {
            check(wl_display_roundtrip(a.display)>=0,"Pointer roundtrip failed");
            puts("PUMP");fflush(stdout);
            command=fgetc(stdin);
        }
        check(command == 'A', "Missing renderer frame acknowledgment");
        if (remap && n == 0) {
            while (!image->released) pump(&a,&s);
            wl_surface_attach(surface, NULL, 0, 0);
            wl_surface_commit(surface);
            s.configured = false;
            wl_surface_commit(surface);
            while (!s.configured) pump(&a,&s);
        }
    }
    // Storage lifetime is independent of the drawing callback. Two distinct
    // allocations; retain both until the actual release events.
    wl_surface_attach(surface, NULL, 0, 0);
    wl_surface_commit(surface);
    for (unsigned n = 0; n < (remap ? 1u : frames); ++n) {
        while (!images[n].released) pump(&a,&s);
    }
    // Drain leave on the still-live pointer/surface before destroying proxies.
    if (a.pointer||a.keyboard) check(wl_display_roundtrip(a.display)>=0,"Input unmap roundtrip failed");
    printf("RELEASE %u\n",frames); fflush(stdout);
    for (unsigned n = 0; n < (remap ? 1u : frames); ++n) {
        wl_buffer_destroy(images[n].buffer);
        munmap(images[n].pixels, BYTES);
    }
    xdg_toplevel_destroy(top);
    xdg_surface_destroy(xdg);
    wl_surface_destroy(surface);
    xdg_wm_base_destroy(a.wm);
    wl_shm_destroy(a.shm);
    wl_compositor_destroy(a.compositor);
    if (a.pointer) wl_pointer_destroy(a.pointer);
    if (a.keyboard) wl_keyboard_destroy(a.keyboard);
    if (a.seat) wl_seat_destroy(a.seat);
    wl_registry_destroy(registry);
    check(wl_display_roundtrip(a.display) >= 0, "Final protocol roundtrip failed");
    wl_display_disconnect(a.display);
    return 0;
}
