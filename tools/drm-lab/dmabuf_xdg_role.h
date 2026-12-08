/* Controlled XDG role fixture. Included after struct lab and destroy_request.
 * No general role lifecycle or untrusted protocol implementation. */
#ifndef SUPRA_DMABUF_XDG_ROLE_H
#define SUPRA_DMABUF_XDG_ROLE_H
static void top_gone(struct wl_resource *r) {
    struct lab *lab=wl_resource_get_user_data(r);
    lab->top=NULL;
}
static void xdg_gone(struct wl_resource *r) {
    struct lab *lab=wl_resource_get_user_data(r);
    lab->xdg=NULL;
}
static const struct xdg_toplevel_interface top_impl={.destroy=destroy_request};
static void get_top(struct wl_client *c,struct wl_resource *r,uint32_t id) {
    struct lab *lab=wl_resource_get_user_data(r);
    if(lab->top||lab->serial){wl_client_post_implementation_error(c,"duplicate fixture role");return;}
    lab->top=wl_resource_create(c,&xdg_toplevel_interface,1,id);
    if(!lab->top){wl_client_post_no_memory(c);return;}
    wl_resource_set_implementation(lab->top,&top_impl,lab,top_gone);
}
static void ack_configure(struct wl_client *c,struct wl_resource *r,uint32_t serial) {
    struct lab *lab=wl_resource_get_user_data(r);
    if(!lab->serial||lab->serial!=serial||lab->acked){
        wl_client_post_implementation_error(c,"wrong fixture configure");return;
    }
    lab->acked=true;
    printf("SUPRA_DMABUF_XDG_ACK=%s:%u\n",case_name(lab->mode),serial);
}
static void destroy_xdg(struct wl_client *c,struct wl_resource *r) {
    struct lab *lab=wl_resource_get_user_data(r);
    if(lab->top){wl_client_post_implementation_error(c,"role still alive");return;}
    wl_resource_destroy(r);
}
static const struct xdg_surface_interface xdg_impl={
    .destroy=destroy_xdg,.get_toplevel=get_top,.ack_configure=ack_configure
};
static void get_xdg(struct wl_client *c,struct wl_resource *r,uint32_t id,struct wl_resource *surface) {
    struct lab *lab=wl_resource_get_user_data(r);
    if(surface!=lab->surface||lab->xdg||lab->serial){
        wl_client_post_implementation_error(c,"wrong fixture surface");return;
    }
    lab->xdg=wl_resource_create(c,&xdg_surface_interface,1,id);
    if(!lab->xdg){wl_client_post_no_memory(c);return;}
    wl_resource_set_implementation(lab->xdg,&xdg_impl,lab,xdg_gone);
}
static const struct xdg_wm_base_interface wm_impl={.destroy=destroy_request,.get_xdg_surface=get_xdg};
static void bind_xdg(struct wl_client *c,void *data,uint32_t version,uint32_t id) {
    (void)version;
    struct wl_resource *r=wl_resource_create(c,&xdg_wm_base_interface,1,id);
    if(!r){wl_client_post_no_memory(c);return;}
    wl_resource_set_implementation(r,&wm_impl,data,NULL);
}
#endif
