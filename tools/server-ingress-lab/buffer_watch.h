/* Test-only observation of real wl_buffer resource destruction.
 * Identity belongs to the connection, not to a surface or backing allocation.
 * Detach listeners before wl_client destroys remaining resources. */
#ifndef SUPRA_BUFFER_WATCH_H
#define SUPRA_BUFFER_WATCH_H
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <wayland-server.h>

struct buffer_registry {
    struct wl_list watches;
    unsigned client;
    void (*retire)(unsigned,uint32_t);
};
struct buffer_watch {
    struct wl_list link;
    struct wl_listener destroy;
    struct buffer_registry *owner;
    struct wl_resource *resource;
    uint32_t object;
};
static inline void buffer_registry_init(struct buffer_registry *r,unsigned client,void (*retire)(unsigned,uint32_t)) {
    wl_list_init(&r->watches);r->client=client;r->retire=retire;
}
static inline void buffer_watch_remove(struct buffer_watch *w) {
    wl_list_remove(&w->destroy.link);wl_list_remove(&w->link);free(w);
}
static inline void buffer_watch_destroyed(struct wl_listener *listener,void *data) {
    (void)data;
    struct buffer_watch *w=wl_container_of(listener,w,destroy);
    struct buffer_registry *r=w->owner;
    uint32_t id=w->object;
    buffer_watch_remove(w);
    r->retire(r->client,id);
}
static inline bool buffer_registry_watch(struct buffer_registry *r,struct wl_resource *buffer) {
    struct buffer_watch *w;
    wl_list_for_each(w,&r->watches,link) if (w->resource==buffer) return true;
    w=calloc(1,sizeof *w);
    if (!w) return false;
    w->owner=r;w->resource=buffer;w->object=wl_resource_get_id(buffer);
    w->destroy.notify=buffer_watch_destroyed;
    wl_list_insert(&r->watches,&w->link);
    wl_resource_add_destroy_listener(buffer,&w->destroy);
    return true;
}
static inline struct wl_resource *buffer_registry_find(struct buffer_registry *r,uint32_t object) {
    struct buffer_watch *w;
    wl_list_for_each(w,&r->watches,link) if (w->object==object) return w->resource;
    return NULL;
}
static inline void buffer_registry_clear(struct buffer_registry *r) {
    struct buffer_watch *w,*next;
    wl_list_for_each_safe(w,next,&r->watches,link) buffer_watch_remove(w);
}
#endif
