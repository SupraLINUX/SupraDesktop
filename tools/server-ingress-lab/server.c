/* Test-only one-client xdg-shell v1 server. It deliberately exposes only
 * the subset exercised by the controlled lab client, not production globals.
 * Real resource/SHM access uses libwayland-server, not hand-written wire parsing. */
#define _GNU_SOURCE
#include <wayland-server.h>
#include "xdg-shell-server-protocol.h"
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

enum { W=160,H=96,BYTES=W*H*4 };
struct app {
    struct wl_display *display;
    struct wl_resource *surface,*xdg,*top,*attached,*callback;
    struct wl_listener disconnect, buffer_destroy;
    bool has_attach, watching, configured, mapped, remap;
    unsigned frames;
};
static struct app app;
static void check(bool ok,const char *message) {
    if (!ok) { fprintf(stderr,"server lab: %s\n",message); exit(EXIT_FAILURE); }
}
static void response(void) {
    char line[32];
    check(fgets(line,sizeof line,stdin) && !strcmp(line,"OK\n"),"Rust ingress rejected event");
}
static void command(const char *name) { puts(name); fflush(stdout); response(); }
static void destroy(struct wl_client *c,struct wl_resource *r) { (void)c; wl_resource_destroy(r); }
static void disconnected(struct wl_listener *l,void *data) {
    (void)l;(void)data;wl_display_terminate(app.display);
}
static void buffer_gone(struct wl_listener *l,void *data) {
    (void)data;wl_list_remove(&l->link);app.watching=false;app.attached=NULL;
}
static void stop_watch(void) {
    if (app.watching) { wl_list_remove(&app.buffer_destroy.link); app.watching=false; }
}
static void attach(struct wl_client *c,struct wl_resource *r,struct wl_resource *b,int32_t x,int32_t y) {
    (void)c;(void)r;check(x==0&&y==0,"unsupported attach offset");
    stop_watch();app.attached=b;app.has_attach=true;
    if (b) { app.buffer_destroy.notify=buffer_gone;wl_resource_add_destroy_listener(b,&app.buffer_destroy);app.watching=true; }
}
static void damage(struct wl_client *c,struct wl_resource *r,int32_t x,int32_t y,int32_t w,int32_t h) {
    (void)c;(void)r;(void)x;(void)y;(void)w;(void)h;
}
static void region(struct wl_client *c,struct wl_resource *r,struct wl_resource *reg) { (void)c;(void)r;(void)reg; }
static void frame(struct wl_client *c,struct wl_resource *r,uint32_t id) {
    (void)r;check(!app.callback,"overlapping frame request");
    app.callback=wl_resource_create(c,&wl_callback_interface,1,id);
    check(app.callback!=NULL,"callback allocation");
}
static void commit(struct wl_client *c,struct wl_resource *r) {
    (void)c;(void)r;
    check(app.xdg&&app.top,"missing toplevel role");
    if (!app.configured) {
        check(!app.has_attach&&!app.callback&&!app.mapped,"initial commit must be empty");
        uint32_t serial=wl_display_next_serial(app.display);
        printf("INIT %u\n",serial);fflush(stdout);response();
        struct wl_array states;wl_array_init(&states);
        xdg_toplevel_send_configure(app.top,W,H,&states);
        wl_array_release(&states);
        xdg_surface_send_configure(app.xdg,serial);
        app.configured=true;
        return;
    }
    if (!app.has_attach) return;
    app.has_attach=false;
    struct wl_resource *b=app.attached;
    stop_watch();app.attached=NULL;
    if (!b) {
        check(app.mapped&&!app.callback&&(app.frames==2||(app.remap&&app.frames==1)),"unexpected unmap");
        command("UNMAP");app.mapped=false;app.configured=false;return;
    }
    check(app.callback&&app.frames<2,"unexpected buffer commit");
    struct wl_shm_buffer *shm=wl_shm_buffer_get(b);
    check(shm&&wl_shm_buffer_get_width(shm)==W&&wl_shm_buffer_get_height(shm)==H&&
          wl_shm_buffer_get_stride(shm)==W*4&&wl_shm_buffer_get_format(shm)==WL_SHM_FORMAT_XRGB8888,
          "unsupported shm layout");
    uint8_t copy[BYTES];
    wl_shm_buffer_begin_access(shm);
    memcpy(copy,wl_shm_buffer_get_data(shm),sizeof copy);
    wl_shm_buffer_end_access(shm);
    printf("MAP %u %u\n",wl_resource_get_id(b),wl_resource_get_id(app.callback));
    check(fwrite(copy,1,sizeof copy,stdout)==sizeof copy,"bridge write");
    fflush(stdout);response();
    // Independent wire events: Rust verified storage release after its copy
    // and frame eligibility after the accepted CPU presentation boundary.
    wl_buffer_send_release(b);
    struct timespec ts;check(clock_gettime(CLOCK_MONOTONIC,&ts)==0,"clock");
    wl_callback_send_done(app.callback,(uint32_t)((uint64_t)ts.tv_sec*1000+ts.tv_nsec/1000000));
    wl_resource_destroy(app.callback);app.callback=NULL;
    app.mapped=true;app.frames++;
}
static void destroy_surface(struct wl_client *c,struct wl_resource *r) {
    (void)c;check(!app.mapped&&!app.callback&&app.frames==2,"surface destroyed too early");
    command("DESTROY");stop_watch();app.surface=NULL;wl_resource_destroy(r);
}
static const struct wl_surface_interface surface_impl={
    .destroy=destroy_surface,.attach=attach,.damage=damage,.frame=frame,
    .set_opaque_region=region,.set_input_region=region,.commit=commit
};
static void create_surface(struct wl_client *c,struct wl_resource *r,uint32_t id) {
    (void)r;check(!app.surface&&!app.frames,"only one controlled surface supported");
    app.surface=wl_resource_create(c,&wl_surface_interface,1,id);
    check(app.surface!=NULL,"surface allocation");
    wl_resource_set_implementation(app.surface,&surface_impl,&app,NULL);
    app.disconnect.notify=disconnected;wl_client_add_destroy_listener(c,&app.disconnect);
}
static const struct wl_compositor_interface compositor_impl={.create_surface=create_surface};
static void bind_compositor(struct wl_client *c,void *data,uint32_t version,uint32_t id) {
    (void)data;(void)version;
    struct wl_resource *r=wl_resource_create(c,&wl_compositor_interface,1,id);
    check(r!=NULL,"compositor allocation");wl_resource_set_implementation(r,&compositor_impl,&app,NULL);
}
static void title(struct wl_client *c,struct wl_resource *r,const char *s) { (void)c;(void)r;(void)s; }
static void destroy_top(struct wl_client *c,struct wl_resource *r) { (void)c;app.top=NULL;wl_resource_destroy(r); }
static const struct xdg_toplevel_interface top_impl={.destroy=destroy_top,.set_title=title,.set_app_id=title};
static void get_top(struct wl_client *c,struct wl_resource *r,uint32_t id) {
    (void)r;check(!app.top,"duplicate role");
    app.top=wl_resource_create(c,&xdg_toplevel_interface,1,id);
    check(app.top!=NULL,"toplevel allocation");
    wl_resource_set_implementation(app.top,&top_impl,&app,NULL);
}
static void ack(struct wl_client *c,struct wl_resource *r,uint32_t serial) {
    (void)c;(void)r;printf("ACK %u\n",serial);fflush(stdout);response();
}
static void geometry(struct wl_client *c,struct wl_resource *r,int32_t x,int32_t y,int32_t w,int32_t h) {
    (void)c;(void)r;(void)x;(void)y;(void)w;(void)h;
}
static void destroy_xdg(struct wl_client *c,struct wl_resource *r) { (void)c;app.xdg=NULL;wl_resource_destroy(r); }
static const struct xdg_surface_interface xdg_impl={
    .destroy=destroy_xdg,.get_toplevel=get_top,.set_window_geometry=geometry,.ack_configure=ack
};
static void get_xdg(struct wl_client *c,struct wl_resource *r,uint32_t id,struct wl_resource *surface) {
    (void)r;check(surface==app.surface&&!app.xdg,"invalid role association");
    app.xdg=wl_resource_create(c,&xdg_surface_interface,1,id);
    check(app.xdg!=NULL,"xdg allocation");wl_resource_set_implementation(app.xdg,&xdg_impl,&app,NULL);
}
static void pong(struct wl_client *c,struct wl_resource *r,uint32_t serial) { (void)c;(void)r;(void)serial; }
static const struct xdg_wm_base_interface wm_impl={.destroy=destroy,.get_xdg_surface=get_xdg,.pong=pong};
static void bind_wm(struct wl_client *c,void *data,uint32_t version,uint32_t id) {
    (void)data;(void)version;
    struct wl_resource *r=wl_resource_create(c,&xdg_wm_base_interface,1,id);
    check(r!=NULL,"wm allocation");wl_resource_set_implementation(r,&wm_impl,&app,NULL);
}
int main(void) {
    app.remap=getenv("SUPRA_SERVER_LIFECYCLE")!=NULL;
    app.display=wl_display_create();check(app.display!=NULL,"display");
    check(wl_display_init_shm(app.display)==0,"shm");
    check(wl_global_create(app.display,&wl_compositor_interface,1,NULL,bind_compositor)!=NULL,"compositor global");
    check(wl_global_create(app.display,&xdg_wm_base_interface,1,NULL,bind_wm)!=NULL,"wm global");
    check(wl_display_add_socket(app.display,"supra-ingress")==0,"private socket");
    wl_display_run(app.display);
    check(app.frames==2&&!app.surface,"incomplete client lifecycle");
    wl_display_destroy_clients(app.display);wl_display_destroy(app.display);
    return 0;
}
