/* Independent private test client keyboard listener. */
#ifndef SUPRA_KEYBOARD_CLIENT_H
#define SUPRA_KEYBOARD_CLIENT_H
#include <wayland-client.h>
#include <stddef.h>
#ifdef SUPRA_KEYBOARD_LAB
struct wl_keyboard *keyboard_client_bind(struct wl_seat *seat);
#else
static inline struct wl_keyboard *keyboard_client_bind(struct wl_seat *seat) { (void)seat;return NULL; }
#endif
#endif
