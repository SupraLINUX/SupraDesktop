/* Single immutable capability declaration for a private laboratory seat. */
#ifndef SUPRA_SEAT_LAB_H
#define SUPRA_SEAT_LAB_H
#include <stdbool.h>
#include <wayland-server.h>
bool seat_lab_init(struct wl_display *display,bool pointer,bool keyboard);
#endif
