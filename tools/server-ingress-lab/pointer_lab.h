/* Test-only pointer adapter, no device or focus policy. */
#ifndef SUPRA_POINTER_LAB_H
#define SUPRA_POINTER_LAB_H
#include <wayland-server.h>
#include <stdbool.h>
void pointer_lab_get(struct wl_client *client,struct wl_resource *seat,uint32_t id);
bool pointer_lab_send(struct wl_display *display,struct wl_resource *surface,char kind,int a,int b);
#endif
