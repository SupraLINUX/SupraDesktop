#define _GNU_SOURCE
#include "dmabuf_fixture.h"
#include "linux-dmabuf-client.h"
#include "xdg-shell-client.h"
#include "linux-drm-syncobj-client.h"
#include "dmabuf_syncobj.h"
#include <wayland-client.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>

struct client_state {
    struct zwp_linux_dmabuf_v1 *factory;
    struct wl_buffer *buffer;
    struct wl_compositor *compositor;
    struct xdg_wm_base *wm;
    struct wp_linux_drm_syncobj_manager_v1 *manager;
    uint32_t configure_serial;
    bool sized;
    enum lab_case mode;
    unsigned advertised,created,failed,releases;
};

static void format(void *data,struct zwp_linux_dmabuf_v1 *factory,uint32_t value) {
    (void)data;(void)factory;(void)value;
}
static void modifier(void *data,struct zwp_linux_dmabuf_v1 *factory,uint32_t fmt,uint32_t hi,uint32_t lo) {
    (void)factory;
    struct client_state *s=data;
    if(fmt==DRM_FORMAT_XRGB8888&&hi==0&&lo==0)++s->advertised;
}
static const struct zwp_linux_dmabuf_v1_listener factory_listener={.format=format,.modifier=modifier};
static void global(void *data,struct wl_registry *reg,uint32_t name,const char *interface,uint32_t version) {
    struct client_state *s=data;
    if(!strcmp(interface,zwp_linux_dmabuf_v1_interface.name)&&version==3&&!s->factory) {
        s->factory=wl_registry_bind(reg,name,&zwp_linux_dmabuf_v1_interface,3);
        zwp_linux_dmabuf_v1_add_listener(s->factory,&factory_listener,s);
    } else if(!strcmp(interface,wl_compositor_interface.name)&&version==1&&!s->compositor) {
        s->compositor=wl_registry_bind(reg,name,&wl_compositor_interface,1);
    } else if(!strcmp(interface,xdg_wm_base_interface.name)&&version==1&&!s->wm) {
        s->wm=wl_registry_bind(reg,name,&xdg_wm_base_interface,1);
    } else if(!strcmp(interface,wp_linux_drm_syncobj_manager_v1_interface.name)&&version==1&&!s->manager) {
        s->manager=wl_registry_bind(reg,name,&wp_linux_drm_syncobj_manager_v1_interface,1);
    }
}
static void removed(void *data,struct wl_registry *reg,uint32_t name) {
    (void)data;(void)reg;(void)name;
}
static const struct wl_registry_listener registry_listener={.global=global,.global_remove=removed};
static void created(void *data,struct zwp_linux_buffer_params_v1 *params,struct wl_buffer *buffer) {
    (void)params;
    struct client_state *s=data;s->buffer=buffer;++s->created;
}
static void failed(void *data,struct zwp_linux_buffer_params_v1 *params) {
    (void)params;
    struct client_state *s=data;++s->failed;
}
static const struct zwp_linux_buffer_params_v1_listener params_listener={.created=created,.failed=failed};

static void released(void *data,struct wl_buffer *buffer) {
    (void)buffer;
    struct client_state *s=data;
    ++s->releases;
    printf("SUPRA_DMABUF_CLIENT_RELEASE=%s\n",case_name(s->mode));
}
static const struct wl_buffer_listener buffer_listener={.release=released};

static void configured(void *data,struct xdg_surface *surface,uint32_t serial) {
    struct client_state *s=data;
    s->configure_serial=serial;
    xdg_surface_ack_configure(surface,serial);
}
static const struct xdg_surface_listener xdg_listener={.configure=configured};
static void top_configured(void *data,struct xdg_toplevel *top,int32_t w,int32_t h,struct wl_array *states) {
    (void)top;(void)states;
    struct client_state *s=data;s->sized=w==WIDTH&&h==HEIGHT;
}
static void top_closed(void *data,struct xdg_toplevel *top) {(void)data;(void)top;}
static const struct xdg_toplevel_listener top_listener={.configure=top_configured,.close=top_closed};

#define CHECK(expr) do {if(!(expr)){fprintf(stderr,"dmabuf client %s line %d: %s errno=%d\n",case_name(mode),__LINE__,#expr,errno);goto done;}}while(0)
int client_run(int socket,const char *node,enum lab_case mode) {
    int rc=1,drm=-1,fd=-1;
    uint32_t handle=0,sync_handle=0;
    int sync_fd=-1;
    void *mapping=MAP_FAILED;
    size_t size=0;
    struct wl_display *display=NULL;
    struct wl_registry *reg=NULL;
    struct zwp_linux_buffer_params_v1 *params=NULL;
    struct client_state s={.mode=mode};
    // Fork occurred before the server opened a DRM node. Only the socket
    // is inherited: the client allocates its own original GEM object.
    drm=open(node,O_RDWR|O_CLOEXEC);
    CHECK(drm>=0);
    struct drm_mode_create_dumb d={.width=WIDTH,.height=HEIGHT,.bpp=32};
    CHECK(drm_call(drm,DRM_IOCTL_MODE_CREATE_DUMB,&d)==0);
    handle=d.handle;
    CHECK(handle&&d.pitch>=WIDTH*4u&&d.size>=(uint64_t)d.pitch*HEIGHT&&d.size<=MAX_BYTES);
    size=(size_t)d.size;
    struct drm_prime_handle p={.handle=handle,.flags=DRM_CLOEXEC|DRM_RDWR,.fd=-1};
    CHECK(drm_call(drm,DRM_IOCTL_PRIME_HANDLE_TO_FD,&p)==0);
    fd=p.fd;CHECK(fd>=0);
    mapping=mmap(NULL,size,PROT_READ|PROT_WRITE,MAP_SHARED,fd,0);
    CHECK(mapping!=MAP_FAILED&&sync_cpu(fd,DMA_BUF_SYNC_START|DMA_BUF_SYNC_WRITE));
    for(size_t i=0;i<size;++i)((uint8_t*)mapping)[i]=pattern(i,mode);
    CHECK(sync_cpu(fd,DMA_BUF_SYNC_END|DMA_BUF_SYNC_WRITE));
    CHECK(munmap(mapping,size)==0);mapping=MAP_FAILED;
    CHECK(setenv("WAYLAND_DEBUG","client",1)==0);
    display=wl_display_connect_to_fd(socket);
    CHECK(display!=NULL);
    socket=-1;
    reg=wl_display_get_registry(display);
    CHECK(reg&&wl_registry_add_listener(reg,&registry_listener,&s)==0);
    CHECK(wl_display_roundtrip(display)>=0&&s.factory);
    CHECK((s.compositor!=NULL)==(mode==SURFACE_COMMIT||has_xdg(mode)));
    CHECK((s.wm!=NULL)==has_xdg(mode));
    CHECK((s.manager!=NULL)==(mode==EXPLICIT_SYNC));
    CHECK(wl_display_roundtrip(display)>=0&&s.advertised==1);
    params=zwp_linux_dmabuf_v1_create_params(s.factory);
    CHECK(params&&zwp_linux_buffer_params_v1_add_listener(params,&params_listener,&s)==0);
    zwp_linux_buffer_params_v1_add(params,fd,0,0,mode==BAD_STRIDE?1u:d.pitch,0,0);
    if(mode==IMMEDIATE_CREATE)
        s.buffer=zwp_linux_buffer_params_v1_create_immed(params,WIDTH,HEIGHT,DRM_FORMAT_XRGB8888,0);
    else zwp_linux_buffer_params_v1_create(params,WIDTH,HEIGHT,DRM_FORMAT_XRGB8888,0);
    int roundtrip=wl_display_roundtrip(display);
    if(mode==BAD_STRIDE) {
        const struct wl_interface *interface=NULL;uint32_t object=0;
        CHECK(roundtrip<0&&wl_display_get_error(display)==EPROTO);
        uint32_t error=wl_display_get_protocol_error(display,&interface,&object);
        CHECK(interface==&zwp_linux_buffer_params_v1_interface&&object==wl_proxy_get_id((struct wl_proxy*)params)&&
              error==ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_OUT_OF_BOUNDS&&!s.buffer&&!s.created&&!s.failed);
        printf("SUPRA_DMABUF_CLIENT_ERROR=bad-stride:%u\n",error);
    } else {
        CHECK(roundtrip>=0&&s.buffer&&s.failed==0&&s.created==(mode==IMMEDIATE_CREATE?0u:1u));
    }
    if(mode!=XDG_PERSISTENT) {
        CHECK(close_gem(drm,handle));handle=0;
        CHECK(close(fd)==0);fd=-1;
        if(mode!=EXPLICIT_SYNC){CHECK(close(drm)==0);drm=-1;}
        printf("SUPRA_DMABUF_SOURCE_CLOSED=%s:%zu\n",case_name(mode),size);
    }
    if(mode==SURFACE_COMMIT||has_xdg(mode)) {
        CHECK(wl_buffer_add_listener(s.buffer,&buffer_listener,&s)==0);
        struct wl_surface *surface=wl_compositor_create_surface(s.compositor);
        CHECK(surface);
        struct xdg_surface *xdg=NULL;
        struct xdg_toplevel *top=NULL;
        if(has_xdg(mode)) {
            xdg=xdg_wm_base_get_xdg_surface(s.wm,surface);
            CHECK(xdg&&xdg_surface_add_listener(xdg,&xdg_listener,&s)==0);
            top=xdg_surface_get_toplevel(xdg);
            CHECK(top&&xdg_toplevel_add_listener(top,&top_listener,&s)==0);
            wl_surface_commit(surface);
            CHECK(wl_display_roundtrip(display)>=0&&s.configure_serial&&s.sized);
        }
        struct wp_linux_drm_syncobj_surface_v1 *sync_surface=NULL;
        struct wp_linux_drm_syncobj_timeline_v1 *timeline=NULL;
        if(mode==EXPLICIT_SYNC) {
            struct drm_syncobj_create create={0};
            CHECK(drm_call(drm,DRM_IOCTL_SYNCOBJ_CREATE,&create)==0&&create.handle);
            sync_handle=create.handle;
            CHECK(point_signal(drm,sync_handle,1));
            struct drm_syncobj_handle exported={.handle=sync_handle,.fd=-1};
            CHECK(drm_call(drm,DRM_IOCTL_SYNCOBJ_HANDLE_TO_FD,&exported)==0&&exported.fd>=0);
            sync_fd=exported.fd;
            timeline=wp_linux_drm_syncobj_manager_v1_import_timeline(s.manager,sync_fd);
            CHECK(timeline&&close(sync_fd)==0);sync_fd=-1;
            sync_surface=wp_linux_drm_syncobj_manager_v1_get_surface(s.manager,surface);
            CHECK(sync_surface);
            wp_linux_drm_syncobj_surface_v1_set_acquire_point(sync_surface,timeline,1,2);
            wp_linux_drm_syncobj_surface_v1_set_release_point(sync_surface,timeline,1,3);
        }
        wl_surface_attach(surface,s.buffer,0,0);
        wl_surface_commit(surface);
        if(mode==EXPLICIT_SYNC) {
            // Roundtrip must return even though acquisition is unsignalled.
            CHECK(wl_display_roundtrip(display)>=0&&s.releases==0);
            CHECK(point_wait(drm,sync_handle,RELEASE_POINT,1000000LL)<0&&errno==ETIME);
            printf("SUPRA_DMABUF_CLIENT_SIGNAL=explicit-sync\n");
            CHECK(point_signal(drm,sync_handle,ACQUIRE_POINT));
            CHECK(point_wait(drm,sync_handle,RELEASE_POINT,2000000000LL)==0);
            CHECK(wl_display_roundtrip(display)>=0&&s.releases==0);
            printf("SUPRA_DMABUF_CLIENT_POINT=explicit-sync\n");
            wp_linux_drm_syncobj_surface_v1_destroy(sync_surface);
            wp_linux_drm_syncobj_timeline_v1_destroy(timeline);
            wp_linux_drm_syncobj_manager_v1_destroy(s.manager);
            CHECK(point_destroy(drm,sync_handle));sync_handle=0;
            CHECK(close(drm)==0);drm=-1;
        } else if(multi(mode)) {
            /* Both clients can have a commit pending at the same time. */
            for(unsigned i=0;i<400&&!s.releases;++i) {
                CHECK(wl_display_roundtrip(display)>=0);
                if(!s.releases)usleep(1000);
            }
            CHECK(s.releases==1);
        } else CHECK(wl_display_roundtrip(display)>=0&&s.releases==1);
        if(mode==XDG_PERSISTENT) {
            // Reuse is legal only after the first real wire release.
            mapping=mmap(NULL,size,PROT_READ|PROT_WRITE,MAP_SHARED,fd,0);
            CHECK(mapping!=MAP_FAILED&&sync_cpu(fd,DMA_BUF_SYNC_START|DMA_BUF_SYNC_WRITE));
            for(size_t i=0;i<size;++i)((uint8_t*)mapping)[i]=persistent_pattern(i,2);
            CHECK(sync_cpu(fd,DMA_BUF_SYNC_END|DMA_BUF_SYNC_WRITE));
            CHECK(munmap(mapping,size)==0);mapping=MAP_FAILED;
            printf("SUPRA_DMABUF_CLIENT_REWRITE=xdg-persistent:%zu\n",size);
            CHECK(close_gem(drm,handle));handle=0;
            CHECK(close(fd)==0);fd=-1;
            CHECK(close(drm)==0);drm=-1;
            printf("SUPRA_DMABUF_SOURCE_CLOSED=xdg-persistent:%zu\n",size);
            wl_surface_attach(surface,s.buffer,0,0);
            wl_surface_commit(surface);
            CHECK(wl_display_roundtrip(display)>=0&&s.releases==2);
        }
        if(top)xdg_toplevel_destroy(top);
        if(xdg)xdg_surface_destroy(xdg);
        wl_surface_destroy(surface);
        if(s.wm){xdg_wm_base_destroy(s.wm);s.wm=NULL;}
        wl_compositor_destroy(s.compositor);s.compositor=NULL;
    }
    if(mode!=BAD_STRIDE) {
        zwp_linux_buffer_params_v1_destroy(params);params=NULL;
        wl_buffer_destroy(s.buffer);s.buffer=NULL;
        zwp_linux_dmabuf_v1_destroy(s.factory);s.factory=NULL;
        CHECK(wl_display_roundtrip(display)>=0);
        printf("SUPRA_DMABUF_CLIENT_DESTROY=%s\n",case_name(mode));
    }
    rc=0;
done:
    if(mapping!=MAP_FAILED)munmap(mapping,size);
    if(handle&&drm>=0)close_gem(drm,handle);
    if(fd>=0)close(fd);
    if(sync_fd>=0)close(sync_fd);
    if(sync_handle&&drm>=0)point_destroy(drm,sync_handle);
    if(drm>=0)close(drm);
    if(display)wl_display_disconnect(display);
    else if(socket>=0)close(socket);
    return rc;
}
