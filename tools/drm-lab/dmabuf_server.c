#define _GNU_SOURCE
#include "dmabuf_fixture.h"
#include "linux-dmabuf-server.h"
#include "xdg-shell-server.h"
#include "linux-drm-syncobj-server.h"
#include "dmabuf_syncobj.h"
#include <wayland-server.h>
#include <fcntl.h>
#include <signal.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <time.h>

struct lab {
    enum lab_case mode;
    int drm,retained;
    size_t size;
    unsigned params_created,params_destroyed,created,destroyed,rejected;
    bool gone;
    struct wl_resource *buffer, *surface, *xdg, *top;
    uint32_t serial;
    bool acked;
    struct wl_resource *sync_surface,*timeline;
    uint32_t sync_handle;
    uint64_t acquire,release;
    bool pending,signalled;
    int control;
    pid_t worker;
    unsigned attached, commits, releases, surface_destroyed;
    struct wl_listener disconnect;
};
struct params {
    struct lab *lab;
    int fd;
    uint32_t offset,stride;
    uint64_t modifier;
    bool used;
};
static void destroy_request(struct wl_client *c,struct wl_resource *r) {
    (void)c;wl_resource_destroy(r);
}
static void buffer_destroy(struct wl_resource *r) {
    struct lab *lab=wl_resource_get_user_data(r);
    lab->buffer=NULL;
    ++lab->destroyed;
    printf("SUPRA_DMABUF_RESOURCE_DESTROY=%s\n",case_name(lab->mode));
}
static const struct wl_buffer_interface buffer_impl={.destroy=destroy_request};
static void params_destroy(struct wl_resource *r) {
    struct params *p=wl_resource_get_user_data(r);
    if(p->fd>=0)close(p->fd);
    ++p->lab->params_destroyed;
    free(p);
}
static void add(struct wl_client *c,struct wl_resource *r,int32_t fd,uint32_t plane,uint32_t offset,uint32_t stride,uint32_t hi,uint32_t lo) {
    (void)c;
    struct params *p=wl_resource_get_user_data(r);
    if(p->used||plane!=0||p->fd>=0) {
        close(fd);
        uint32_t code=p->used?ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_ALREADY_USED:
            plane!=0?ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_PLANE_IDX:ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_PLANE_SET;
        wl_resource_post_error(r,code,"invalid controlled plane");
        return;
    }
    p->fd=fd;p->offset=offset;p->stride=stride;p->modifier=((uint64_t)hi<<32)|lo;
    printf("SUPRA_DMABUF_PLANE=%s:%u:%u:%u\n",case_name(p->lab->mode),plane,offset,stride);
}
static void make_buffer(struct wl_client *c,struct wl_resource *r,uint32_t id,int32_t width,int32_t height,uint32_t format,uint32_t flags) {
    struct params *p=wl_resource_get_user_data(r);
    struct lab *lab=p->lab;
    if(p->used) {
        wl_resource_post_error(r,ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_ALREADY_USED,"params already used");return;
    }
    p->used=true;
    if(p->fd<0) {wl_resource_post_error(r,ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_INCOMPLETE,"missing plane");return;}
    if(width!=WIDTH||height!=HEIGHT) {
        wl_resource_post_error(r,ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_INVALID_DIMENSIONS,"fixture dimensions");return;
    }
    if(format!=DRM_FORMAT_XRGB8888||p->modifier!=DRM_FORMAT_MOD_LINEAR||flags!=0) {
        wl_resource_post_error(r,ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_INVALID_FORMAT,"fixture format/modifier");return;
    }
    off_t end=lseek(p->fd,0,SEEK_END);
    if(end<0||lseek(p->fd,0,SEEK_SET)<0)goto import_failed;
    if(p->offset!=0||p->stride<WIDTH*4u||(uint64_t)p->offset+(uint64_t)p->stride*(uint64_t)height>(uint64_t)end||
       end>MAX_BYTES) {
        ++lab->rejected;
        printf("SUPRA_DMABUF_REJECT=%s:6\n",case_name(lab->mode));
        wl_resource_post_error(r,ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_OUT_OF_BOUNDS,"invalid fixture bounds");return;
    }
    if(getenv("SUPRA_LAB_EGL_LEASE")&&has_xdg(lab->mode)&&
       (p->stride!=WIDTH*4u||end!=WIDTH*HEIGHT*4u))goto import_failed;
    struct drm_prime_handle in={.fd=p->fd};
    if(drm_call(lab->drm,DRM_IOCTL_PRIME_FD_TO_HANDLE,&in)<0||!in.handle)goto import_failed;
    if(!close_gem(lab->drm,in.handle))goto import_failed;
    // Transfer the received fd from params to the test-only backing owner.
    // No copy, mapping, producer fd or GEM handle is retained by this path.
    if(lab->retained>=0)goto import_failed;
    struct wl_resource *buffer=wl_resource_create(c,&wl_buffer_interface,1,id);
    if(!buffer){wl_client_post_no_memory(c);return;}
    lab->retained=p->fd;p->fd=-1;lab->size=(size_t)end;
    wl_resource_set_implementation(buffer,&buffer_impl,lab,buffer_destroy);
    lab->buffer=buffer;
    ++lab->created;
    printf("SUPRA_DMABUF_IMPORTED=%s:%zu:%u\n",case_name(lab->mode),lab->size,id!=0);
    if(id==0)zwp_linux_buffer_params_v1_send_created(r,buffer);
    return;
import_failed:
    if(id==0)zwp_linux_buffer_params_v1_send_failed(r);
    else wl_resource_post_error(r,ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_INVALID_WL_BUFFER,"DRM import failed");
}
static void create(struct wl_client *c,struct wl_resource *r,int32_t w,int32_t h,uint32_t fmt,uint32_t flags) {
    make_buffer(c,r,0,w,h,fmt,flags);
}
static void create_immed(struct wl_client *c,struct wl_resource *r,uint32_t id,int32_t w,int32_t h,uint32_t fmt,uint32_t flags) {
    make_buffer(c,r,id,w,h,fmt,flags);
}
static const struct zwp_linux_buffer_params_v1_interface params_impl={
    .destroy=destroy_request,.add=add,.create=create,.create_immed=create_immed
};
static void create_params(struct wl_client *c,struct wl_resource *r,uint32_t id) {
    struct lab *lab=wl_resource_get_user_data(r);
    struct params *p=calloc(1,sizeof *p);
    if(!p){wl_client_post_no_memory(c);return;}
    struct wl_resource *res=wl_resource_create(c,&zwp_linux_buffer_params_v1_interface,3,id);
    if(!res){free(p);wl_client_post_no_memory(c);return;}
    p->lab=lab;p->fd=-1;++lab->params_created;
    wl_resource_set_implementation(res,&params_impl,p,params_destroy);
}
static const struct zwp_linux_dmabuf_v1_interface factory_impl={.destroy=destroy_request,.create_params=create_params};
static void bind_factory(struct wl_client *c,void *data,uint32_t version,uint32_t id) {
    struct wl_resource *r=wl_resource_create(c,&zwp_linux_dmabuf_v1_interface,(int)version,id);
    if(!r){wl_client_post_no_memory(c);return;}
    wl_resource_set_implementation(r,&factory_impl,data,NULL);
    if(version>=3)zwp_linux_dmabuf_v1_send_modifier(r,DRM_FORMAT_XRGB8888,0,0);
    else zwp_linux_dmabuf_v1_send_format(r,DRM_FORMAT_XRGB8888);
}
static void disconnected(struct wl_listener *listener,void *data) {
    (void)data;
    struct lab *lab=wl_container_of(listener,lab,disconnect);
    lab->gone=true;
    wl_list_remove(&listener->link);
}
static bool verify_bytes(struct lab *lab,const char *marker) {
    void *map=mmap(NULL,lab->size,PROT_READ,MAP_SHARED,lab->retained,0);
    if(map==MAP_FAILED)return false;
    bool ok=sync_cpu(lab->retained,DMA_BUF_SYNC_START|DMA_BUF_SYNC_READ);
    if(ok) {
        size_t mismatches=0;
        for(size_t i=0;i<lab->size;++i)if(((uint8_t*)map)[i]!=(lab->mode==XDG_PERSISTENT?persistent_pattern(i,lab->commits):pattern(i,lab->mode)))++mismatches;
        ok=sync_cpu(lab->retained,DMA_BUF_SYNC_END|DMA_BUF_SYNC_READ)&&mismatches==0;
    }
    munmap(map,lab->size);
    if(ok)printf("SUPRA_DMABUF_%s=%s:%zu\n",marker,case_name(lab->mode),lab->size);
    return ok;
}
// Real XDG v1 initial configure/ack and descriptor-backed canonical lease
// are deliberately isolated from the previous bare surface case.
#include "dmabuf_xdg_role.h"
#include "dmabuf_syncobj_server.h"

static bool canonical_lease(struct lab *lab) {
    char surface[16],buffer[16],serial[16],size[32];
    snprintf(surface,sizeof surface,"%u",wl_resource_get_id(lab->surface));
    snprintf(buffer,sizeof buffer,"%u",wl_resource_get_id(lab->buffer));
    snprintf(serial,sizeof serial,"%u",lab->serial);
    snprintf(size,sizeof size,"%zu",lab->size);
    fflush(stdout);
    pid_t pid=fork();
    if(pid==0) {
        if(dup2(lab->retained,STDIN_FILENO)<0)_exit(125);
        execl("/supra-lab","supra-lab","--dmabuf-lease",surface,buffer,serial,size,case_name(lab->mode),(char*)NULL);
        _exit(126);
    }
    if(pid<0)return false;
    int status;
    pid_t result;
    do {result=waitpid(pid,&status,0);} while(result<0&&errno==EINTR);
    return result==pid&&WIFEXITED(status)&&WEXITSTATUS(status)==0;
}
#include "dmabuf_persistent_server.h"
// Bare wl_surface v1 only in the dedicated controlled commit case.
// No role, presentation, scene mutation or general client support.
static void surface_destroyed(struct wl_resource *r) {
    struct lab *lab=wl_resource_get_user_data(r);
    lab->surface=NULL;
    ++lab->surface_destroyed;
}
static void surface_attach(struct wl_client *c,struct wl_resource *r,struct wl_resource *b,int32_t x,int32_t y) {
    struct lab *lab=wl_resource_get_user_data(r);
    if(!b||b!=lab->buffer||x||y||lab->attached!=lab->commits||lab->commits>=(lab->mode==XDG_PERSISTENT?2u:1u)||
       (has_xdg(lab->mode)&&(!lab->acked||!lab->top))) {
        wl_client_post_implementation_error(c,"unexpected controlled attachment");return;
    }
    ++lab->attached;
    printf("SUPRA_DMABUF_SURFACE_ATTACH=%s\n",case_name(lab->mode));
}
static void surface_commit(struct wl_client *c,struct wl_resource *r) {
    struct lab *lab=wl_resource_get_user_data(r);
    if(has_xdg(lab->mode)&&!lab->serial&&!lab->attached&&lab->top) {
        struct wl_array states;wl_array_init(&states);
        xdg_toplevel_send_configure(lab->top,WIDTH,HEIGHT,&states);
        wl_array_release(&states);
        lab->serial=wl_display_next_serial(wl_client_get_display(c));
        xdg_surface_send_configure(lab->xdg,lab->serial);
        printf("SUPRA_DMABUF_XDG_CONFIGURE=%s:%u\n",case_name(lab->mode),lab->serial);
        return;
    }
    if(lab->attached!=lab->commits+1||lab->commits>=(lab->mode==XDG_PERSISTENT?2u:1u)||!lab->buffer||
       (has_xdg(lab->mode)&&!lab->acked)) {
        wl_client_post_implementation_error(c,"unexpected controlled commit");return;
    }
    ++lab->commits;
    printf("SUPRA_DMABUF_SURFACE_COMMIT=%s\n",case_name(lab->mode));
    if(multi(lab->mode)) return; /* shared event loop dispatches canonical work */
    if(lab->mode==EXPLICIT_SYNC) {
        if(!lab->sync_surface||!lab->sync_handle||lab->acquire!=ACQUIRE_POINT||lab->release!=RELEASE_POINT||
           point_wait(lab->drm,lab->sync_handle,lab->acquire,1000000LL)==0||errno!=ETIME||
           point_wait(lab->drm,lab->sync_handle,lab->release,1000000LL)==0||errno!=ETIME) {
            wl_client_post_implementation_error(c,"unexpected explicit point state");return;
        }
        lab->pending=true;
        printf("SUPRA_DMABUF_ACQUIRE_BLOCKED=explicit-sync\n");
        return;
    }
    // CPU reads are synchronous and bracketed with DMA_BUF_IOCTL_SYNC.
    // The fixture intentionally never reads client storage for this commit
    // after release. The later retained read is a distinct lifetime probe;
    // the controlled producer is already gone and cannot reuse the bytes.
    bool consumed=lab->mode==XDG_PERSISTENT?persistent_commit(lab):lab->mode==XDG_LEASE?canonical_lease(lab):verify_bytes(lab,"COMMITTED_BYTES");
    if(!consumed) {
        wl_client_post_implementation_error(c,"committed byte mismatch");return;
    }
    wl_buffer_send_release(lab->buffer);
    ++lab->releases;
    printf("SUPRA_DMABUF_RELEASE=%s\n",case_name(lab->mode));
}
static const struct wl_surface_interface surface_impl={
    .destroy=destroy_request,.attach=surface_attach,.commit=surface_commit
};
static void create_surface(struct wl_client *c,struct wl_resource *r,uint32_t id) {
    struct lab *lab=wl_resource_get_user_data(r);
    if(lab->surface||lab->surface_destroyed) {
        wl_client_post_implementation_error(c,"one fixture surface only");return;
    }
    struct wl_resource *surface=wl_resource_create(c,&wl_surface_interface,1,id);
    if(!surface){wl_client_post_no_memory(c);return;}
    lab->surface=surface;
    wl_resource_set_implementation(surface,&surface_impl,lab,surface_destroyed);
}
static const struct wl_compositor_interface compositor_impl={.create_surface=create_surface};
static void bind_compositor(struct wl_client *c,void *data,uint32_t version,uint32_t id) {
    (void)version;
    struct wl_resource *r=wl_resource_create(c,&wl_compositor_interface,1,id);
    if(!r){wl_client_post_no_memory(c);return;}
    wl_resource_set_implementation(r,&compositor_impl,data,NULL);
}
static bool run_case(const char *node,enum lab_case mode) {
    int pair[2];
    if(socketpair(AF_UNIX,SOCK_STREAM|SOCK_CLOEXEC,0,pair)<0)return false;
    printf("SUPRA_DMABUF_CASE_BEGIN=%s\n",case_name(mode));fflush(stdout);
    pid_t child=fork();
    if(child==0) {
        close(pair[0]);
        int rc=client_run(pair[1],node,mode);
        fflush(NULL);_exit(rc);
    }
    close(pair[1]);
    if(child<0){close(pair[0]);return false;}
    struct lab lab={.mode=mode,.drm=-1,.retained=-1,.control=-1};
    struct wl_display *display=NULL;
    bool ok=false,waited=false;
    int status=0;
    lab.drm=open(node,O_RDWR|O_CLOEXEC);
    if(lab.drm<0)goto done;
    display=wl_display_create();
    if(!display||!wl_global_create(display,&zwp_linux_dmabuf_v1_interface,3,&lab,bind_factory))goto done;
    if((mode==SURFACE_COMMIT||has_xdg(mode))&&!wl_global_create(display,&wl_compositor_interface,1,&lab,bind_compositor))goto done;
    if(has_xdg(mode)&&!wl_global_create(display,&xdg_wm_base_interface,1,&lab,bind_xdg))goto done;
    if(mode==EXPLICIT_SYNC&&!wl_global_create(display,&wp_linux_drm_syncobj_manager_v1_interface,1,&lab,bind_sync))goto done;
    struct wl_client *c=wl_client_create(display,pair[0]);
    if(!c)goto done;
    pair[0]=-1;
    lab.disconnect.notify=disconnected;
    wl_client_add_destroy_listener(c,&lab.disconnect);
    struct timespec start,now;
    if(clock_gettime(CLOCK_MONOTONIC,&start)<0)goto done;
    for(;;) {
        if(wl_event_loop_dispatch(wl_display_get_event_loop(display),50)<0&&errno!=EINTR)goto done;
        if(lab.pending) {
            if(lab.gone||!lab.buffer||!lab.surface)goto done;
            int ready=point_wait(lab.drm,lab.sync_handle,lab.acquire,1000000LL);
            if(ready==0) {
                if(point_wait(lab.drm,lab.sync_handle,lab.release,1000000LL)==0||errno!=ETIME)goto done;
                printf("SUPRA_DMABUF_ACQUIRE_READY=explicit-sync\n");
                if(!canonical_lease(&lab))goto done;
                if(point_wait(lab.drm,lab.sync_handle,lab.release,1000000LL)==0||errno!=ETIME)goto done;
                if(!point_signal(lab.drm,lab.sync_handle,lab.release))goto done;
                lab.pending=false;lab.signalled=true;
                printf("SUPRA_DMABUF_POINT_RELEASE=explicit-sync\n");
            } else if(errno!=ETIME)goto done;
        }
        wl_display_flush_clients(display);
        if(!waited) {
            pid_t result=waitpid(child,&status,WNOHANG);
            if(result<0&&errno!=EINTR)goto done;
            waited=result==child;
        }
        if(waited&&lab.gone)break;
        if(clock_gettime(CLOCK_MONOTONIC,&now)<0||now.tv_sec-start.tv_sec>10)goto done;
    }
    // Event dispatch returned, so the destroyed client's resource cleanup
    // is complete. The child process has exited, not just sent destroy.
    if(!WIFEXITED(status)||WEXITSTATUS(status)!=0||lab.params_created!=1||lab.params_destroyed!=1)goto done;
    printf("SUPRA_DMABUF_CLIENT_GONE=%s\n",case_name(mode));
    if(mode==BAD_STRIDE)
        ok=lab.rejected==1&&lab.created==0&&lab.destroyed==0&&lab.retained<0;
    else {
        bool commit_ok=(mode==SURFACE_COMMIT||has_xdg(mode))?
            lab.attached==(mode==XDG_PERSISTENT?2u:1u)&&lab.commits==lab.attached&&lab.releases==(mode==EXPLICIT_SYNC?0u:lab.attached)&&lab.surface_destroyed==1:
            lab.attached==0&&lab.commits==0&&lab.releases==0&&lab.surface_destroyed==0;
        if(has_xdg(mode))commit_ok=commit_ok&&lab.serial&&lab.acked&&!lab.top&&!lab.xdg;
        if(mode==XDG_PERSISTENT)commit_ok=commit_ok&&lab.worker==0&&lab.control<0;
        if(mode==EXPLICIT_SYNC)commit_ok=commit_ok&&lab.signalled&&!lab.pending&&!lab.sync_surface&&!lab.timeline&&lab.sync_handle;
        ok=commit_ok&&lab.rejected==0&&lab.created==1&&lab.destroyed==1&&lab.retained>=0&&verify_bytes(&lab,"RETAINED_BYTES");
    }
done:
    if(!waited){kill(child,SIGKILL);while(waitpid(child,&status,0)<0&&errno==EINTR){}}
    if(lab.control>=0)close(lab.control);
    if(lab.worker>0){kill(lab.worker,SIGKILL);while(waitpid(lab.worker,&status,0)<0&&errno==EINTR){}}
    if(display){wl_display_destroy_clients(display);wl_display_destroy(display);}
    if(pair[0]>=0)close(pair[0]);
    if(lab.retained>=0)close(lab.retained);
    if(lab.sync_handle&&lab.drm>=0&&!point_destroy(lab.drm,lab.sync_handle))ok=false;
    if(lab.drm>=0)close(lab.drm);
    printf("SUPRA_DMABUF_CASE_END=%s:%s\n",case_name(mode),ok?"PASS":"FAIL");
    return ok;
}
#include "dmabuf_multiclient_server.h"
int main(int argc,char **argv) {
    setvbuf(stdout,NULL,_IOLBF,0);
    if(argc==4&&!strcmp(argv[1],"--read-lease")) {
        char *end=NULL;
        errno=0;
        unsigned long n=strtoul(argv[2],&end,10);
        if(errno||!end||*end||n<WIDTH*HEIGHT*4u||n>MAX_BYTES)return 2;
        enum lab_case mode=!strcmp(argv[3],"xdg-lease")?XDG_LEASE:!strcmp(argv[3],"explicit-sync")?EXPLICIT_SYNC:BAD_STRIDE;
        if(!strcmp(argv[3],"multi-a"))mode=MULTI_A;
        if(!strcmp(argv[3],"multi-b"))mode=MULTI_B;
        unsigned round=0;
        if(!strcmp(argv[3],"persistent-1")){mode=XDG_PERSISTENT;round=1;}
        if(!strcmp(argv[3],"persistent-2")){mode=XDG_PERSISTENT;round=2;}
        if(!has_xdg(mode))return 2;
        struct lab lab={.mode=mode,.retained=STDIN_FILENO,.size=(size_t)n,.commits=round};
        return verify_bytes(&lab,"COMMITTED_BYTES")?0:1;
    }
    if(argc!=2)return 2;
    for(enum lab_case mode=ASYNC_CREATE;mode<=XDG_PERSISTENT;mode++)
        if(!run_case(argv[1],mode))return 1;
    return run_multi(argv[1])?0:1;
}
