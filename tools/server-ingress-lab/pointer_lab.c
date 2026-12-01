/* Bounded wl_seat v1 pointer resources. All target decisions arrive from
 * the trusted Rust bridge; no client-provided target or injection API. */
#define _GNU_SOURCE
#include "pointer_lab.h"
#include <stdint.h>
#include <time.h>

static struct { struct wl_resource *pointer; } slots[2];

static void pointer_destroyed(struct wl_resource *resource) {
    for (unsigned i=0;i<2;i++) if (slots[i].pointer==resource) slots[i].pointer=NULL;
}
static void cursor(struct wl_client *c,struct wl_resource *p,uint32_t serial,struct wl_resource *s,int32_t x,int32_t y) {
    (void)c;(void)serial;(void)x;(void)y;
    if (s) wl_resource_post_error(p,WL_POINTER_ERROR_ROLE,"Cursor surfaces outside this lab");
}
static const struct wl_pointer_interface pointer_impl={.set_cursor=cursor};
static void get_pointer(struct wl_client *client,struct wl_resource *seat,uint32_t id) {
    unsigned free_slot=2;
    for (unsigned i=0;i<2;i++) {
        if (slots[i].pointer && wl_resource_get_client(slots[i].pointer)==client) {
            wl_resource_post_error(seat,0,"One pointer per controlled client");return;
        }
        if (!slots[i].pointer) free_slot=i;
    }
    if (free_slot==2) { wl_resource_post_error(seat,0,"Lab pointer capacity");return; }
    struct wl_resource *p=wl_resource_create(client,&wl_pointer_interface,1,id);
    if (!p) { wl_client_post_no_memory(client);return; }
    slots[free_slot].pointer=p;
    wl_resource_set_implementation(p,&pointer_impl,NULL,pointer_destroyed);
}
static void unsupported(struct wl_client *c,struct wl_resource *r,uint32_t id) {
    (void)c;(void)id;wl_resource_post_error(r,0,"Capability not advertised");
}
static const struct wl_seat_interface seat_impl={.get_pointer=get_pointer,.get_keyboard=unsupported,.get_touch=unsupported};
static void bind_seat(struct wl_client *c,void *data,uint32_t version,uint32_t id) {
    (void)data;(void)version;
    struct wl_resource *r=wl_resource_create(c,&wl_seat_interface,1,id);
    if (!r) { wl_client_post_no_memory(c);return; }
    wl_resource_set_implementation(r,&seat_impl,NULL,NULL);
    wl_seat_send_capabilities(r,WL_SEAT_CAPABILITY_POINTER);
}
bool pointer_lab_init(struct wl_display *display) {
    return wl_global_create(display,&wl_seat_interface,1,NULL,bind_seat)!=NULL;
}
bool pointer_lab_send(struct wl_display *display,struct wl_resource *surface,char kind,int a,int b) {
    if (!surface) return false;
    struct wl_resource *p=NULL;
    for (unsigned i=0;i<2;i++) if (slots[i].pointer && wl_resource_get_client(slots[i].pointer)==wl_resource_get_client(surface)) p=slots[i].pointer;
    if (!p) return false;
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC,&ts)!=0) return false;
    uint32_t ms=(uint32_t)((uint64_t)ts.tv_sec*1000+ts.tv_nsec/1000000);
    if ((kind=='E'||kind=='M')&&(a< -8388608||a>8388607||b< -8388608||b>8388607)) return false;
    switch(kind) {
    case 'E': wl_pointer_send_enter(p,wl_display_next_serial(display),surface,wl_fixed_from_int(a),wl_fixed_from_int(b));break;
    case 'L': wl_pointer_send_leave(p,wl_display_next_serial(display),surface);break;
    case 'M': wl_pointer_send_motion(p,ms,wl_fixed_from_int(a),wl_fixed_from_int(b));break;
    case 'B':
        if (a<=0||(b!=0&&b!=1)) return false;
        wl_pointer_send_button(p,wl_display_next_serial(display),ms,(uint32_t)a,(uint32_t)b);break;
    default:return false;
    }
    return true;
}
