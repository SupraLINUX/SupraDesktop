/* Test-only keyboard transport; focus and key policy belong to Rust. */
#ifndef SUPRA_KEYBOARD_LAB_H
#define SUPRA_KEYBOARD_LAB_H
#include <wayland-server.h>
#include <stdbool.h>
#ifdef SUPRA_KEYBOARD_LAB
void keyboard_lab_get(struct wl_client *client,struct wl_resource *seat,uint32_t id);
bool keyboard_lab_send(struct wl_display *display,struct wl_resource *surface,char kind,const char *args);
#else
static inline void keyboard_lab_get(struct wl_client *client,struct wl_resource *seat,uint32_t id) {
    (void)client;(void)id;wl_resource_post_error(seat,WL_SEAT_ERROR_MISSING_CAPABILITY,"Keyboard not compiled");
}
static inline bool keyboard_lab_send(struct wl_display *display,struct wl_resource *surface,char kind,const char *args) {
    (void)display;(void)surface;(void)kind;(void)args;return false;
}
#endif
#endif
