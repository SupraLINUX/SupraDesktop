/* Test-only wl_seat v1. Resource implementation and focus policy remain separate. */
#include "seat_lab.h"
#include "pointer_lab.h"
#include "keyboard_lab.h"
#include <stdint.h>

static uint32_t capabilities;

static bool has(struct wl_resource *seat,uint32_t capability) {
    const uint32_t *caps=wl_resource_get_user_data(seat);
    if (caps&&(*caps&capability)) return true;
    wl_resource_post_error(seat,WL_SEAT_ERROR_MISSING_CAPABILITY,"Capability not advertised");
    return false;
}
static void get_pointer(struct wl_client *client,struct wl_resource *seat,uint32_t id) {
    if (has(seat,WL_SEAT_CAPABILITY_POINTER)) pointer_lab_get(client,seat,id);
}
static void get_keyboard(struct wl_client *client,struct wl_resource *seat,uint32_t id) {
    if (has(seat,WL_SEAT_CAPABILITY_KEYBOARD)) keyboard_lab_get(client,seat,id);
}
static void get_touch(struct wl_client *client,struct wl_resource *seat,uint32_t id) {
    (void)client;(void)id;
    wl_resource_post_error(seat,WL_SEAT_ERROR_MISSING_CAPABILITY,"Touch not advertised");
}
static const struct wl_seat_interface seat_impl={.get_pointer=get_pointer,.get_keyboard=get_keyboard,.get_touch=get_touch};
static void bind_seat(struct wl_client *client,void *data,uint32_t version,uint32_t id) {
    (void)version;
    struct wl_resource *seat=wl_resource_create(client,&wl_seat_interface,1,id);
    if (!seat) { wl_client_post_no_memory(client);return; }
    wl_resource_set_implementation(seat,&seat_impl,data,NULL);
    wl_seat_send_capabilities(seat,*(const uint32_t *)data);
}
bool seat_lab_init(struct wl_display *display,bool pointer,bool keyboard) {
    if (capabilities||(!pointer&&!keyboard)) return false;
#ifndef SUPRA_KEYBOARD_LAB
    if (keyboard) return false;
#endif
    capabilities=(pointer?WL_SEAT_CAPABILITY_POINTER:0)|(keyboard?WL_SEAT_CAPABILITY_KEYBOARD:0);
    return wl_global_create(display,&wl_seat_interface,1,&capabilities,bind_seat)!=NULL;
}
