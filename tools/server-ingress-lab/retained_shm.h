/* CI-only Wayland >=1.24. Retain actual wl_shm_buffer references, never
 * retain a dead wl_resource or assume a pool ref alone protects its buffer.
 * Controlled client uses size-sealed memfd, no hostile-input claim.
 * All libwayland access and reference changes are on the server thread. */
#ifndef SUPRA_RETAINED_SHM_H
#define SUPRA_RETAINED_SHM_H
struct retained {
    struct wl_shm_buffer *buffer;
    struct wl_listener destroyed;
    bool dead;
    unsigned token;
};
static struct retained retained_slots[5];
static unsigned retained_count;
static void retained_destroyed(struct wl_listener *listener,void *data) {
    (void)data;
    struct retained *s=wl_container_of(listener,s,destroyed);
    wl_list_remove(&s->destroyed.link);
    s->dead=true;
    fprintf(stderr,"SUPRA_SHM_DESTROY %u\n",s->token);
}
static bool retained_acquire(struct wl_shm_buffer *buffer,struct wl_resource *resource) {
    if (retained_count>=5) return false;
    struct retained *s=&retained_slots[retained_count++];
    s->token=retained_count;
    s->buffer=wl_shm_buffer_ref(buffer);
    if (!s->buffer) return false;
    s->destroyed.notify=retained_destroyed;
    wl_resource_add_destroy_listener(resource,&s->destroyed);
    fprintf(stderr,"SUPRA_SHM_RETAIN %u %u\n",s->token,wl_resource_get_id(resource));
    return true;
}
static bool retained_dead(unsigned token) {
    return token>0&&token<=retained_count&&retained_slots[token-1].buffer&&retained_slots[token-1].dead;
}
static bool retained_read(unsigned token) {
    if (token==0||token>retained_count) return false;
    struct retained *s=&retained_slots[token-1];
    if (!s->buffer) return false;
    uint8_t copy[BYTES];
    wl_shm_buffer_begin_access(s->buffer);
    memcpy(copy,wl_shm_buffer_get_data(s->buffer),sizeof copy);
    wl_shm_buffer_end_access(s->buffer);
    fprintf(stderr,"SUPRA_SHM_READ %u %s\n",token,s->dead?"dead":"live");
    if (!s->dead) wl_list_remove(&s->destroyed.link);
    wl_shm_buffer_unref(s->buffer);
    s->buffer=NULL;
    fprintf(stderr,"SUPRA_SHM_UNREF %u\n",token);
    return fwrite(copy,1,sizeof copy,stdout)==sizeof copy&&fflush(stdout)==0;
}
static bool retained_empty(void) {
    if (retained_count!=5) return false;
    for (unsigned i=0;i<retained_count;++i) if (retained_slots[i].buffer) return false;
    return true;
}
#endif
