/* Bounded one-surface/one-timeline test adapter. The handle lives until
 * case teardown, even if the protocol timeline resource is destroyed.
 * Not a general implementation of this protocol. */
#ifndef SUPRA_SYNCOBJ_SERVER_H
#define SUPRA_SYNCOBJ_SERVER_H
static void timeline_gone(struct wl_resource *r) {
    struct lab *lab=wl_resource_get_user_data(r);lab->timeline=NULL;
}
static const struct wp_linux_drm_syncobj_timeline_v1_interface timeline_impl={.destroy=destroy_request};
static void import_timeline(struct wl_client *c,struct wl_resource *r,uint32_t id,int32_t fd) {
    struct lab *lab=wl_resource_get_user_data(r);
    struct drm_syncobj_handle in={.fd=fd};
    bool ok=!lab->sync_handle&&drm_call(lab->drm,DRM_IOCTL_SYNCOBJ_FD_TO_HANDLE,&in)==0&&in.handle;
    close(fd);
    if(!ok){wl_resource_post_error(r,WP_LINUX_DRM_SYNCOBJ_MANAGER_V1_ERROR_INVALID_TIMELINE,"fixture import");return;}
    lab->sync_handle=in.handle;
    lab->timeline=wl_resource_create(c,&wp_linux_drm_syncobj_timeline_v1_interface,1,id);
    if(!lab->timeline){wl_client_post_no_memory(c);return;}
    wl_resource_set_implementation(lab->timeline,&timeline_impl,lab,timeline_gone);
    printf("SUPRA_DMABUF_TIMELINE_IMPORTED=explicit-sync\n");
}
static void sync_gone(struct wl_resource *r) {
    struct lab *lab=wl_resource_get_user_data(r);lab->sync_surface=NULL;
}
static void set_point(struct wl_client *c,struct wl_resource *r,struct wl_resource *timeline,uint32_t hi,uint32_t lo,bool acquire) {
    struct lab *lab=wl_resource_get_user_data(r);
    if(!lab->surface||timeline!=lab->timeline||lab->commits) {
        wl_client_post_implementation_error(c,"unexpected fixture timeline");return;
    }
    uint64_t point=((uint64_t)hi<<32)|lo;
    if(acquire)lab->acquire=point;else lab->release=point;
}
static void set_acquire(struct wl_client *c,struct wl_resource *r,struct wl_resource *t,uint32_t hi,uint32_t lo) {
    set_point(c,r,t,hi,lo,true);
}
static void set_release(struct wl_client *c,struct wl_resource *r,struct wl_resource *t,uint32_t hi,uint32_t lo) {
    set_point(c,r,t,hi,lo,false);
}
static const struct wp_linux_drm_syncobj_surface_v1_interface sync_impl={
    .destroy=destroy_request,.set_acquire_point=set_acquire,.set_release_point=set_release
};
static void get_sync_surface(struct wl_client *c,struct wl_resource *r,uint32_t id,struct wl_resource *surface) {
    struct lab *lab=wl_resource_get_user_data(r);
    if(surface!=lab->surface||lab->sync_surface){
        wl_resource_post_error(r,WP_LINUX_DRM_SYNCOBJ_MANAGER_V1_ERROR_SURFACE_EXISTS,"fixture surface");return;
    }
    lab->sync_surface=wl_resource_create(c,&wp_linux_drm_syncobj_surface_v1_interface,1,id);
    if(!lab->sync_surface){wl_client_post_no_memory(c);return;}
    wl_resource_set_implementation(lab->sync_surface,&sync_impl,lab,sync_gone);
}
static const struct wp_linux_drm_syncobj_manager_v1_interface manager_impl={
    .destroy=destroy_request,.get_surface=get_sync_surface,.import_timeline=import_timeline
};
static void bind_sync(struct wl_client *c,void *data,uint32_t version,uint32_t id) {
    (void)version;
    struct wl_resource *r=wl_resource_create(c,&wp_linux_drm_syncobj_manager_v1_interface,1,id);
    if(!r){wl_client_post_no_memory(c);return;}
    wl_resource_set_implementation(r,&manager_impl,data,NULL);
}
#endif
