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
#ifdef XDG_FIXTURE
#include "xdg-shell-client.h"
#include "keyboard_client.h"
static struct wl_compositor *compositor;
static struct xdg_wm_base *wm;
static struct wl_surface *surface;
static struct xdg_surface *xs;
static struct xdg_toplevel *top;
static int configured, released;
static int state_dirty, state_active;
static int suggested_width=64;
static int resize_active;
static uint32_t resize_press;
static struct wl_seat *seat;
static struct wl_pointer *pointer;
static int has_pointer,has_keyboard;
static struct wl_keyboard *keyboard;
static void caps(void*d,struct wl_seat*s,uint32_t c){(void)d;(void)s;has_pointer=(c&WL_SEAT_CAPABILITY_POINTER)!=0;has_keyboard=(c&WL_SEAT_CAPABILITY_KEYBOARD)!=0;}
static const struct wl_seat_listener seat_listener={.capabilities=caps};
static void enter(void*d,struct wl_pointer*p,uint32_t serial,struct wl_surface*s,wl_fixed_t x,wl_fixed_t y){
    (void)d;(void)p;(void)serial;if(s!=surface)exit(13);
    fprintf(stderr,"SUPRA_POINTER E %d %d\n",wl_fixed_to_int(x),wl_fixed_to_int(y));
}
static void leave(void*d,struct wl_pointer*p,uint32_t serial,struct wl_surface*s){
    (void)d;(void)p;(void)serial;if(s!=surface)exit(13);fputs("SUPRA_POINTER L\n",stderr);
}
static void motion(void*d,struct wl_pointer*p,uint32_t time,wl_fixed_t x,wl_fixed_t y){
    (void)d;(void)p;(void)time;fprintf(stderr,"SUPRA_POINTER M %d %d\n",wl_fixed_to_int(x),wl_fixed_to_int(y));
}
static void button(void*d,struct wl_pointer*p,uint32_t serial,uint32_t time,uint32_t code,uint32_t state){
    (void)d;(void)p;(void)time;fprintf(stderr,"SUPRA_POINTER B %u %u\n",code,state);
    if(getenv("SUPRA_LAB_INTERACTIVE")&&code==272){
        if(state==WL_POINTER_BUTTON_STATE_PRESSED){
            resize_press=serial;
            xdg_toplevel_resize(top,seat,serial-1,XDG_TOPLEVEL_RESIZE_EDGE_RIGHT);
            xdg_toplevel_resize(top,seat,serial,XDG_TOPLEVEL_RESIZE_EDGE_RIGHT);
            xdg_toplevel_resize(top,seat,serial,XDG_TOPLEVEL_RESIZE_EDGE_RIGHT);
        }
    }
}
static void axis(void*d,struct wl_pointer*p,uint32_t time,uint32_t a,wl_fixed_t v){
    (void)d;(void)p;(void)time;(void)a;(void)v;exit(14);
}
static const struct wl_pointer_listener pointer_listener={.enter=enter,.leave=leave,.motion=motion,.button=button,.axis=axis};
static void ping(void *d, struct xdg_wm_base *w, uint32_t serial) { (void)d; xdg_wm_base_pong(w,serial); }
static const struct xdg_wm_base_listener wm_listener={.ping=ping};
static void configure(void *d, struct xdg_surface *x, uint32_t serial) {
    (void)d; xdg_surface_ack_configure(x,serial);
    if(getenv("SUPRA_LAB_ACTIVATION")){
        fprintf(stderr,"SUPRA_ACTIVATION_CONFIG %u %d\n",serial,state_active);
        if(configured)state_dirty=1;
    }
    if(getenv("SUPRA_LAB_INTERACTIVE")){
        fprintf(stderr,"SUPRA_RESIZE_CONFIG %u %d %d\n",serial,suggested_width,resize_active);
        if(configured&&!resize_active)state_dirty=1;
    }
    configured=1;
}
static const struct xdg_surface_listener xs_listener={.configure=configure};
static void top_configure(void *d,struct xdg_toplevel *t,int32_t w,int32_t h,struct wl_array *states) {
    (void)d;(void)t;
    if((w==64||w==48)&&h==32) suggested_width=w;else exit(12);
    if(getenv("SUPRA_LAB_INTERACTIVE")){
        resize_active=0;
        if(states->size%sizeof(uint32_t)!=0)exit(21);
        uint32_t *state;
        wl_array_for_each(state,states){
            if(*state!=XDG_TOPLEVEL_STATE_RESIZING||resize_active)exit(21);
            resize_active=1;
        }
    }
    if(getenv("SUPRA_LAB_ACTIVATION")){
        state_active=0;
        if(states->size%sizeof(uint32_t)!=0)exit(19);
        uint32_t *state;
        wl_array_for_each(state,states){
            if(*state!=XDG_TOPLEVEL_STATE_ACTIVATED||state_active)exit(19);
            state_active=1;
        }
    }
}
static void top_close(void *d,struct xdg_toplevel *t){(void)d;(void)t;}
static const struct xdg_toplevel_listener top_listener={.configure=top_configure,.close=top_close};
static void release(void *d,struct wl_buffer *b){(void)d;(void)b;released=1;}
static const struct wl_buffer_listener buffer_listener={.release=release};
#endif

static void global(void *data, struct wl_registry *registry, uint32_t name,
                   const char *interface, uint32_t version) {
    (void)data; (void)version;
    if (strcmp(interface, wl_shm_interface.name) == 0)
        shm = wl_registry_bind(registry, name, &wl_shm_interface, 1);
#ifdef XDG_FIXTURE
    if (strcmp(interface,wl_compositor_interface.name)==0)
        compositor=wl_registry_bind(registry,name,&wl_compositor_interface,1);
    if (strcmp(interface,xdg_wm_base_interface.name)==0)
        wm=wl_registry_bind(registry,name,&xdg_wm_base_interface,1);
    if (strcmp(interface,wl_seat_interface.name)==0){
        seat=wl_registry_bind(registry,name,&wl_seat_interface,1);
        wl_seat_add_listener(seat,&seat_listener,NULL);
    }
#endif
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
    int width=64;
#ifdef XDG_FIXTURE
    width=suggested_width;
#endif
    struct wl_buffer *buffer = wl_shm_pool_create_buffer(pool, 0, width, 32, 256, WL_SHM_FORMAT_XRGB8888);
    wl_shm_pool_destroy(pool);
    if (!buffer || wl_display_roundtrip(display) < 0) return NULL;
#ifdef XDG_FIXTURE
    released=0;
    wl_buffer_add_listener(buffer,&buffer_listener,NULL);
    wl_surface_attach(surface,buffer,0,0);
    wl_surface_damage(surface,0,0,width,32);
    wl_surface_commit(surface);
    while (!released) if (wl_display_roundtrip(display)<0) return NULL;
    /* Drain any resize configure sent with the release before reporting ready. */
    if (wl_display_roundtrip(display)<0) return NULL;
#endif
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
#ifdef XDG_FIXTURE
    if (!compositor || !wm) return 9;
    if(seat){
        if(wl_display_roundtrip(display)<0||!has_pointer)return 15;
        pointer=wl_seat_get_pointer(seat);
        if(!pointer||wl_pointer_add_listener(pointer,&pointer_listener,NULL)<0)return 16;
        if(has_keyboard){
            keyboard=keyboard_client_bind(seat);
            if(!keyboard||wl_display_roundtrip(display)<0)return 18;
        }
    }
    xdg_wm_base_add_listener(wm,&wm_listener,NULL);
    surface=wl_compositor_create_surface(compositor);
    xs=xdg_wm_base_get_xdg_surface(wm,surface);
    xdg_surface_add_listener(xs,&xs_listener,NULL);
    top=xdg_surface_get_toplevel(xs);
    xdg_toplevel_add_listener(top,&top_listener,NULL);
    wl_surface_commit(surface);
    while (!configured) if (wl_display_roundtrip(display)<0) return 10;
#endif
    struct wl_buffer *buffer = make_buffer(display, value);
    if (!buffer) return 4;
    for (;;) {
        int command = getchar();
        if (command == 'n') {
            wl_buffer_destroy(buffer);
            if (wl_display_roundtrip(display) < 0) return 5;
            buffer = make_buffer(display, (unsigned char)(value + 1));
            if (!buffer) return 6;
        } else if (command == 'p') {
            if(wl_display_roundtrip(display)<0)return 17;
#ifdef XDG_FIXTURE
            if(getenv("SUPRA_LAB_INTERACTIVE")&&wl_display_roundtrip(display)<0)return 21;
            if(state_dirty){
                if(getenv("SUPRA_LAB_INTERACTIVE")){
                    /* Replay the original press only after the final non-resizing
                     * configure: the operation consumed the actual release. */
                    xdg_toplevel_resize(top,seat,resize_press,XDG_TOPLEVEL_RESIZE_EDGE_RIGHT);
                }
                wl_surface_commit(surface);state_dirty=0;
                if(wl_display_roundtrip(display)<0)return 20;
                if(getenv("SUPRA_LAB_INTERACTIVE"))fprintf(stderr,"SUPRA_RESIZE_END_COMMIT %d\n",suggested_width);
                else fprintf(stderr,"SUPRA_ACTIVATION_COMMIT %d\n",state_active);
            }
#endif
            puts("PUMP");fflush(stdout);
        } else if (command == 'q') {
            wl_buffer_destroy(buffer);
            if (wl_display_roundtrip(display) < 0) return 7;
#ifdef XDG_FIXTURE
            xdg_toplevel_destroy(top);
            xdg_surface_destroy(xs);
            wl_surface_destroy(surface);
            xdg_wm_base_destroy(wm);
            wl_compositor_destroy(compositor);
            if(pointer)wl_pointer_destroy(pointer);
            if(keyboard)wl_keyboard_destroy(keyboard);
            if(seat)wl_seat_destroy(seat);
            if(wl_display_roundtrip(display)<0) return 11;
#endif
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
