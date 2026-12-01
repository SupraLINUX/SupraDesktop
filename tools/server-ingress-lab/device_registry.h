/* Private v1 seat resource registry, independent of focus and key policy.
 * Records live exactly as long as their wl_resource, not its wire number. */
#ifndef SUPRA_DEVICE_REGISTRY_H
#define SUPRA_DEVICE_REGISTRY_H
#include <stdbool.h>
#include <stddef.h>
#include <stdlib.h>
#include <wayland-server.h>

struct device_registry {
    struct wl_list entries;
    size_t count;
    bool initialized;
};
struct device_entry {
    struct wl_list link;
    struct device_registry *owner;
    struct wl_resource *resource;
};
static inline void device_init(struct device_registry *registry) {
    if (!registry->initialized) {
        wl_list_init(&registry->entries);
        registry->initialized=true;
    }
}
static inline struct wl_resource *device_find(struct device_registry *registry,struct wl_client *client) {
    device_init(registry);
    struct device_entry *entry;
    wl_list_for_each(entry,&registry->entries,link) {
        if (wl_resource_get_client(entry->resource)==client) return entry->resource;
    }
    return NULL;
}
static inline bool device_admit(struct device_registry *registry,struct wl_client *client,struct wl_resource *seat) {
    if (device_find(registry,client)) {
        wl_resource_post_error(seat,0,"One resource per device per controlled client");return false;
    }
    const size_t limit=getenv("SUPRA_SERVER_RECONNECT_SEAT")?3u:2u;
    if (registry->count>=limit) {
        wl_resource_post_error(seat,0,"Lab device capacity");return false;
    }
    return true;
}
static inline void device_destroyed(struct wl_resource *resource) {
    struct device_entry *entry=wl_resource_get_user_data(resource);
    wl_list_remove(&entry->link);
    --entry->owner->count;
    free(entry);
}
static inline bool device_register(struct device_registry *registry,struct wl_resource *resource,const void *impl) {
    struct device_entry *entry=calloc(1,sizeof *entry);
    if (!entry) {
        struct wl_client *client=wl_resource_get_client(resource);
        wl_resource_destroy(resource);
        wl_client_post_no_memory(client);
        return false;
    }
    device_init(registry);
    entry->owner=registry;entry->resource=resource;
    wl_list_insert(&registry->entries,&entry->link);
    ++registry->count;
    wl_resource_set_implementation(resource,impl,entry,device_destroyed);
    return true;
}
#endif
