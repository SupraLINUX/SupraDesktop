/* Test-only bounded connection-scoped xdg-shell v1 server. It deliberately exposes only
 * the subset exercised by the controlled lab client, not production globals.
 * Real resource/SHM access uses libwayland-server, not hand-written wire parsing. */
#define _GNU_SOURCE
#include <wayland-server.h>
#include "xdg-shell-server-protocol.h"
#include "pointer_lab.h"
#include "keyboard_lab.h"
#include "seat_lab.h"
#include "buffer_watch.h"
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

enum { W=160,H=96,BYTES=W*H*4 };
#ifdef SUPRA_RETAINED_SHM
#include "retained_shm.h"
#endif
struct connection {
    unsigned id,created_surfaces,live_surfaces;
    struct wl_client *client;
    struct wl_list link,surfaces;
    struct buffer_registry buffers;
    struct wl_listener disconnect;
};
struct app {
    struct connection *owner;
    uint32_t object;
    struct wl_list link;
    struct wl_resource *surface,*xdg,*top,*attached,*callback;
    struct wl_listener buffer_destroy;
    bool has_attach, watching, configured, mapped, remap;
    unsigned frames;
};
static struct wl_list live_connections;
static struct wl_display *display;
static bool multi, remap, pointer_mode, keyboard_mode, reconnect, multisurface, async_buffers;
static unsigned created, retired, live_count;
static unsigned total_limit(void) { return reconnect?4u:multi?2u:1u; }
static unsigned live_limit(void) { return reconnect?3u:multi?2u:1u; }
static struct connection *find_connection(struct wl_client *client) {
    struct connection *c;
    wl_list_for_each(c,&live_connections,link) if (c->client==client) return c;
    return NULL;
}
static struct app *find_app(unsigned id) {
    struct connection *c;
    wl_list_for_each(c,&live_connections,link) {
        if (c->id==id&&c->live_surfaces==1) {
            struct app *a;
            wl_list_for_each(a,&c->surfaces,link) return a;
        }
    }
    return NULL;
}
static struct app *find_surface(unsigned id,uint32_t object) {
    struct connection *c;
    wl_list_for_each(c,&live_connections,link) {
        if (c->id!=id) continue;
        struct app *a;
        wl_list_for_each(a,&c->surfaces,link) if (a->object==object) return a;
    }
    return NULL;
}
static void check(bool ok,const char *message) {
    if (!ok) { fprintf(stderr,"server lab: %s\n",message); exit(EXIT_FAILURE); }
}
static void response(void) {
    char line[4096];
    for (;;) {
        check(fgets(line,sizeof line,stdin)!=NULL,"Rust ingress ended");
        if (!strcmp(line,"OK\n")) return;
#ifdef SUPRA_RETAINED_SHM
        unsigned token;int consumed=0;
        if (sscanf(line,"READ %u%n",&token,&consumed)==1&&!strcmp(line+consumed,"\n")) {
            check(retained_read(token),"invalid retained SHM read");
            continue;
        }
#endif
        unsigned id;char kind;int a,b,used=0;
        if (multisurface) {
            unsigned object;
            if (async_buffers&&sscanf(line,"RELEASE %u %u%n",&id,&object,&used)==2&&!strcmp(line+used,"\n")) {
                struct connection *owner;
                struct wl_resource *resource=NULL;
                wl_list_for_each(owner,&live_connections,link) {
                    if (owner->id==id) resource=buffer_registry_find(&owner->buffers,object);
                }
                check(resource!=NULL,"release target is not live");
                wl_buffer_send_release(resource);
                continue;
            }
            if (keyboard_mode&&sscanf(line,"SKEY %u %u %c%n",&id,&object,&kind,&used)==3) {
                struct app *target=find_surface(id,object);
                check(target&&keyboard_lab_send(display,target->surface,kind,line+used),"Surface keyboard target mismatch");
            } else {
                check(pointer_mode&&sscanf(line,"SPTR %u %u %c %d %d%n",&id,&object,&kind,&a,&b,&used)==5&&
                      !strcmp(line+used,"\n"),"Invalid trusted surface pointer event");
                struct app *target=find_surface(id,object);
                check(target&&pointer_lab_send(display,target->surface,kind,a,b),"Surface pointer target mismatch");
            }
            continue;
        }
        if (keyboard_mode&&sscanf(line,"KEY %u %c%n",&id,&kind,&used)==2) {
            struct app *target=find_app(id);
            check(target&&keyboard_lab_send(display,target->surface,kind,line+used),
                  "Keyboard target/resource mismatch");
            continue;
        }
        check(pointer_mode&&sscanf(line,"PTR %u %c %d %d%n",&id,&kind,&a,&b,&used)==4&&
              !strcmp(line+used,"\n")&&id>=1&&id<=created,"Invalid trusted pointer event");
        struct app *target=find_app(id);
        check(target&&pointer_lab_send(display,target->surface,kind,a,b),"Pointer target/resource mismatch");
    }
}
static void buffer_retired(unsigned client,uint32_t object) {
    printf("BUFFER_DESTROY %u %u\n",client,object);
    fflush(stdout);response();
}
static void prefix(const struct app *a, const char *name) {
    printf("%s",name);
    if (multi) printf(" %u",a->owner->id);
    if (multisurface) printf(" %u %u",a->owner->id,a->object);
}
static void command(const struct app *a,const char *name) {
    prefix(a,name);putchar('\n');fflush(stdout);response();
}
static struct app *state(struct wl_resource *r) {
    struct app *a=wl_resource_get_user_data(r);
    check(a!=NULL,"missing connection state");return a;
}
static void destroy(struct wl_client *c,struct wl_resource *r) { (void)c; wl_resource_destroy(r); }
static void stop_watch(struct app *a) {
    if (a->watching) { wl_list_remove(&a->buffer_destroy.link); a->watching=false; }
}
#ifdef SUPRA_RETAINED_SHM
static void disconnected_idle(void *data) {
    (void)data;
    // wl_client and its resources have been destroyed before idle dispatch.
    check(retained_dead(4)&&retained_dead(5),"live resource after disconnect");
    fprintf(stderr,"SUPRA_SHM_CLIENT_GONE\n");
    printf("DISCONNECT 1\n");fflush(stdout);response();
    check(retained_empty(),"retained backing leak");
    wl_display_terminate(display);
}
#endif
static void disconnected(struct wl_listener *l,void *data) {
    (void)data;
    struct connection *c=wl_container_of(l,c,disconnect);
    // Remove routing and detach all pending-buffer watches before libwayland
    // destroys the remaining resources. Their destructors do not use app data.
    wl_list_remove(&c->link);
    wl_list_remove(&c->disconnect.link);
    check(live_count>0,"live connection accounting");
    --live_count;
    struct app *a,*next;
    wl_list_for_each(a,&c->surfaces,link) stop_watch(a);
    buffer_registry_clear(&c->buffers);
    if (multisurface) {
#ifndef SUPRA_RETAINED_SHM
        printf("DISCONNECT %u\n",c->id);fflush(stdout);response();
#endif
        check(c->created_surfaces==3&&c->live_surfaces==2,"incomplete multisurface lifecycle");
    } else {
        check(c->live_surfaces==1,"legacy surface accounting");
        wl_list_for_each(a,&c->surfaces,link) {
            if (multi) command(a,"DISCONNECT");
            else check(a->frames==2&&!a->surface,"incomplete client lifecycle");
        }
    }
    wl_list_for_each_safe(a,next,&c->surfaces,link) {
        wl_list_remove(&a->link);free(a);
    }
    free(c);
    if (++retired==total_limit()) {
#ifdef SUPRA_RETAINED_SHM
        check(wl_event_loop_add_idle(wl_display_get_event_loop(display),disconnected_idle,NULL)!=NULL,"disconnect idle");
#else
        wl_display_terminate(display);
#endif
    }
}
static void buffer_gone(struct wl_listener *l,void *data) {
    (void)data;struct app *a=wl_container_of(l,a,buffer_destroy);
    wl_list_remove(&l->link);a->watching=false;a->attached=NULL;
}
static void attach(struct wl_client *c,struct wl_resource *r,struct wl_resource *b,int32_t x,int32_t y) {
    (void)c;struct app *a=state(r);check(x==0&&y==0,"unsupported attach offset");
    stop_watch(a);a->attached=b;a->has_attach=true;
    if (b) { a->buffer_destroy.notify=buffer_gone;wl_resource_add_destroy_listener(b,&a->buffer_destroy);a->watching=true; }
}
static void damage(struct wl_client *c,struct wl_resource *r,int32_t x,int32_t y,int32_t w,int32_t h) {
    (void)c;(void)r;(void)x;(void)y;(void)w;(void)h;
}
static void region(struct wl_client *c,struct wl_resource *r,struct wl_resource *reg) { (void)c;(void)r;(void)reg; }
static void frame(struct wl_client *c,struct wl_resource *r,uint32_t id) {
    struct app *a=state(r);check(!a->callback,"overlapping frame request");
    a->callback=wl_resource_create(c,&wl_callback_interface,1,id);
    check(a->callback!=NULL,"callback allocation");
}
static void commit(struct wl_client *c,struct wl_resource *r) {
    (void)c;struct app *a=state(r);
    check(a->xdg&&a->top,"missing toplevel role");
    if (!a->configured) {
        check(!a->has_attach&&!a->callback&&!a->mapped,"initial commit must be empty");
        uint32_t serial=wl_display_next_serial(display);
        prefix(a,"INIT");printf(" %u\n",serial);fflush(stdout);response();
        struct wl_array states;wl_array_init(&states);
        xdg_toplevel_send_configure(a->top,W,H,&states);
        wl_array_release(&states);
        xdg_surface_send_configure(a->xdg,serial);
        a->configured=true;
        return;
    }
    if (!a->has_attach) return;
    a->has_attach=false;
    struct wl_resource *b=a->attached;
    stop_watch(a);a->attached=NULL;
    if (!b) {
        check(a->mapped&&!a->callback&&(a->frames==2||(a->remap&&a->frames==1)),"unexpected unmap");
        command(a,"UNMAP");a->mapped=false;a->configured=false;return;
    }
    check(a->callback&&a->frames<2,"unexpected buffer commit");
    struct wl_shm_buffer *shm=wl_shm_buffer_get(b);
    check(shm&&wl_shm_buffer_get_width(shm)==W&&wl_shm_buffer_get_height(shm)==H&&
          wl_shm_buffer_get_stride(shm)==W*4&&wl_shm_buffer_get_format(shm)==WL_SHM_FORMAT_XRGB8888,
          "unsupported shm layout");
#ifdef SUPRA_RETAINED_SHM
    check(retained_acquire(shm,b),"retain committed SHM");
#endif
    uint8_t copy[BYTES];
    wl_shm_buffer_begin_access(shm);
    memcpy(copy,wl_shm_buffer_get_data(shm),sizeof copy);
    wl_shm_buffer_end_access(shm);
    if (multisurface) check(buffer_registry_watch(&a->owner->buffers,b),"buffer registry");
    prefix(a,"MAP");printf(" %u %u\n",wl_resource_get_id(b),wl_resource_get_id(a->callback));
    check(fwrite(copy,1,sizeof copy,stdout)==sizeof copy,"bridge write");
    fflush(stdout);response();
    // Independent wire events: Rust verified storage release after its copy
    // and frame eligibility after the accepted CPU presentation boundary.
    if (!async_buffers) wl_buffer_send_release(b);
    struct timespec ts;check(clock_gettime(CLOCK_MONOTONIC,&ts)==0,"clock");
    wl_callback_send_done(a->callback,(uint32_t)((uint64_t)ts.tv_sec*1000+ts.tv_nsec/1000000));
    wl_resource_destroy(a->callback);a->callback=NULL;
    a->mapped=true;a->frames++;
}
static void destroy_surface(struct wl_client *c,struct wl_resource *r) {
    (void)c;struct app *a=state(r);check(!a->mapped&&!a->callback&&a->frames==2,"surface destroyed too early");
    check(!a->top&&!a->xdg,"role not destroyed before surface");
    command(a,"DESTROY");stop_watch(a);a->surface=NULL;wl_resource_destroy(r);
    if (multisurface) {
        wl_list_remove(&a->link);
        --a->owner->live_surfaces;
        free(a);
    }
}
static const struct wl_surface_interface surface_impl={
    .destroy=destroy_surface,.attach=attach,.damage=damage,.frame=frame,
    .set_opaque_region=region,.set_input_region=region,.commit=commit
};
static void create_surface(struct wl_client *c,struct wl_resource *r,uint32_t id) {
    struct connection *owner=find_connection(c);
    if (!owner) {
        check(created<total_limit()&&live_count<live_limit(),"connection capacity");
        owner=calloc(1,sizeof *owner);
        if (!owner) { wl_client_post_no_memory(c);return; }
        owner->client=c;owner->id=++created;
        wl_list_init(&owner->surfaces);
        buffer_registry_init(&owner->buffers,owner->id,buffer_retired);
        wl_list_insert(&live_connections,&owner->link);++live_count;
        owner->disconnect.notify=disconnected;
        wl_client_add_destroy_listener(c,&owner->disconnect);
        if (multisurface) {
            printf("CONNECT %u\n",owner->id);fflush(stdout);response();
        }
    }
    if (owner->live_surfaces>=(multisurface?2u:1u)||owner->created_surfaces>=(multisurface?3u:1u)) {
        wl_resource_post_error(r,0,"Controlled surface capacity");return;
    }
    struct app *a=calloc(1,sizeof *a);
    if (!a) { wl_client_post_no_memory(c);return; }
    a->owner=owner;a->object=id;a->remap=remap;
    a->surface=wl_resource_create(c,&wl_surface_interface,1,id);
    check(a->surface!=NULL,"surface allocation");
    wl_resource_set_implementation(a->surface,&surface_impl,a,NULL);
    wl_list_insert(&owner->surfaces,&a->link);
    ++owner->live_surfaces;++owner->created_surfaces;
    if (multisurface) command(a,"CREATE");
    else if (multi) { prefix(a,"CONNECT");printf(" %u\n",id);fflush(stdout);response(); }
}
static const struct wl_compositor_interface compositor_impl={.create_surface=create_surface};
static void bind_compositor(struct wl_client *c,void *data,uint32_t version,uint32_t id) {
    (void)data;(void)version;
    struct wl_resource *r=wl_resource_create(c,&wl_compositor_interface,1,id);
    check(r!=NULL,"compositor allocation");wl_resource_set_implementation(r,&compositor_impl,NULL,NULL);
}
static void title(struct wl_client *c,struct wl_resource *r,const char *s) { (void)c;(void)r;(void)s; }
static void destroy_top(struct wl_client *c,struct wl_resource *r) { (void)c;state(r)->top=NULL;wl_resource_destroy(r); }
static const struct xdg_toplevel_interface top_impl={.destroy=destroy_top,.set_title=title,.set_app_id=title};
static void get_top(struct wl_client *c,struct wl_resource *r,uint32_t id) {
    struct app *a=state(r);check(!a->top,"duplicate role");
    a->top=wl_resource_create(c,&xdg_toplevel_interface,1,id);
    check(a->top!=NULL,"toplevel allocation");
    wl_resource_set_implementation(a->top,&top_impl,a,NULL);
}
static void ack(struct wl_client *c,struct wl_resource *r,uint32_t serial) {
    (void)c;struct app *a=state(r);prefix(a,"ACK");printf(" %u\n",serial);fflush(stdout);response();
}
static void geometry(struct wl_client *c,struct wl_resource *r,int32_t x,int32_t y,int32_t w,int32_t h) {
    (void)c;(void)r;(void)x;(void)y;(void)w;(void)h;
}
static void destroy_xdg(struct wl_client *c,struct wl_resource *r) { (void)c;state(r)->xdg=NULL;wl_resource_destroy(r); }
static const struct xdg_surface_interface xdg_impl={
    .destroy=destroy_xdg,.get_toplevel=get_top,.set_window_geometry=geometry,.ack_configure=ack
};
static void get_xdg(struct wl_client *c,struct wl_resource *r,uint32_t id,struct wl_resource *surface) {
    (void)r;struct app *a=state(surface);check(wl_resource_get_client(surface)==c&&surface==a->surface&&!a->xdg,"invalid role association");
    a->xdg=wl_resource_create(c,&xdg_surface_interface,1,id);
    check(a->xdg!=NULL,"xdg allocation");wl_resource_set_implementation(a->xdg,&xdg_impl,a,NULL);
}
static void pong(struct wl_client *c,struct wl_resource *r,uint32_t serial) { (void)c;(void)r;(void)serial; }
static const struct xdg_wm_base_interface wm_impl={.destroy=destroy,.get_xdg_surface=get_xdg,.pong=pong};
static void bind_wm(struct wl_client *c,void *data,uint32_t version,uint32_t id) {
    (void)data;(void)version;
    struct wl_resource *r=wl_resource_create(c,&xdg_wm_base_interface,1,id);
    check(r!=NULL,"wm allocation");wl_resource_set_implementation(r,&wm_impl,NULL,NULL);
}
int main(void) {
    remap=getenv("SUPRA_SERVER_LIFECYCLE")!=NULL;
    multi=getenv("SUPRA_SERVER_MULTI")!=NULL;
    pointer_mode=getenv("SUPRA_SERVER_POINTER")!=NULL;
    keyboard_mode=getenv("SUPRA_SERVER_KEYBOARD")!=NULL;
    multisurface=getenv("SUPRA_SERVER_MULTISURFACE")!=NULL;
    bool surface_seat=getenv("SUPRA_SERVER_MULTISURFACE_SEAT")!=NULL;
    async_buffers=getenv("SUPRA_SERVER_ASYNC_BUFFERS")!=NULL;
#ifdef SUPRA_RETAINED_SHM
    check(async_buffers&&getenv("SUPRA_SERVER_RETAINED_SHM"),"retained fixture requires async mode");
#else
    check(!getenv("SUPRA_SERVER_RETAINED_SHM"),"retained fixture unavailable");
#endif
    check(!async_buffers||(multisurface&&!surface_seat&&!getenv("SUPRA_SERVER_SHARED_SHM")),"invalid asynchronous buffer fixture");
    check(!(pointer_mode||keyboard_mode)||multi||(multisurface&&surface_seat),"Input requires a controlled seat mode");
    reconnect=getenv("SUPRA_SERVER_RECONNECT")!=NULL;
    check(!reconnect||(multi&&((!pointer_mode&&!keyboard_mode)||(pointer_mode&&keyboard_mode&&getenv("SUPRA_SERVER_RECONNECT_SEAT")))),"invalid reconnect capability fixture");
    check(!(remap&&multi),"incompatible modes");
    check(!surface_seat||(multisurface&&pointer_mode&&keyboard_mode),"invalid surface seat fixture");
    check(!multisurface||(!multi&&!remap&&!reconnect&&((!pointer_mode&&!keyboard_mode)||surface_seat)),"incompatible multisurface fixture");
    wl_list_init(&live_connections);
    display=wl_display_create();check(display!=NULL,"display");
    check(wl_display_init_shm(display)==0,"shm");
    check(wl_global_create(display,&wl_compositor_interface,1,NULL,bind_compositor)!=NULL,"compositor global");
    check(wl_global_create(display,&xdg_wm_base_interface,1,NULL,bind_wm)!=NULL,"wm global");
    if (pointer_mode||keyboard_mode) check(seat_lab_init(display,pointer_mode,keyboard_mode),"private seat global");
    check(wl_display_add_socket(display,"supra-ingress")==0,"private socket");
    wl_display_run(display);
    check(created==total_limit()&&retired==total_limit()&&live_count==0&&wl_list_empty(&live_connections),"incomplete connection lifecycle");
    wl_display_destroy_clients(display);wl_display_destroy(display);
    return 0;
}
