/* Test-only keyboard transport; focus and key policy belong to Rust. */
#ifndef SUPRA_KEYBOARD_LAB_H
#define SUPRA_KEYBOARD_LAB_H
#include <wayland-server.h>
#include <stdbool.h>
#ifdef SUPRA_KEYBOARD_LAB
bool keyboard_lab_init(struct wl_display *display);
bool keyboard_lab_send(struct wl_display *display,struct wl_resource *surface,char kind,const char *args);
#else
static inline bool keyboard_lab_init(struct wl_display *display) { (void)display;return false; }
static inline bool keyboard_lab_send(struct wl_display *display,struct wl_resource *surface,char kind,const char *args) {
    (void)display;(void)surface;(void)kind;(void)args;return false;
}
#endif
#endif
