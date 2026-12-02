/* Test-only DRM UAPI probe, in a disposable networkless virtio-gpu guest.
 * No modesetting, GPU command submission, arbitrary device access or
 * production dependency. CPU-signalled timeline is NOT a device fence. */
#define _GNU_SOURCE
#include <drm.h>
#include <drm_mode.h>
#include <linux/dma-buf.h>
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

static int call(int fd,unsigned long request,void *arg) {
    int result;
    do {result=ioctl(fd,request,arg);} while(result<0&&errno==EINTR);
    return result;
}
static bool cap(int fd,uint64_t id,uint64_t *value) {
    struct drm_get_cap c={.capability=id};
    if(call(fd,DRM_IOCTL_GET_CAP,&c)<0)return false;
    *value=c.value;
    return true;
}
static bool gem_close(int fd,uint32_t handle) {
    struct drm_gem_close c={.handle=handle};
    return call(fd,DRM_IOCTL_GEM_CLOSE,&c)==0;
}
static bool sync_access(int fd,uint64_t flags) {
    struct dma_buf_sync s={.flags=flags};
    return call(fd,DMA_BUF_IOCTL_SYNC,&s)==0;
}
static uint8_t pixel(size_t offset) {return (uint8_t)((offset*37u+offset/7u+19u)&255u);}
#define REQUIRE(expr) do {if(!(expr)){fprintf(stderr,"DRM %s failed at %s:%d errno=%d\n",#expr,__func__,__LINE__,errno);goto done;}}while(0)

static bool prime_lifetime(int producer,int consumer) {
    bool ok=false;
    int original=-1,exported=-1;
    void *mapping=MAP_FAILED;
    struct drm_mode_create_dumb d={.width=64,.height=32,.bpp=32};
    uint32_t source=0,imported=0;
    size_t size=0;
    REQUIRE(call(producer,DRM_IOCTL_MODE_CREATE_DUMB,&d)==0);
    source=d.handle;
    REQUIRE(source&&d.pitch>=64u*4u&&d.size>=(uint64_t)d.pitch*32u&&d.size<=8u*1024u*1024u);
    size=(size_t)d.size;
    struct drm_prime_handle p={.handle=source,.flags=DRM_CLOEXEC|DRM_RDWR,.fd=-1};
    REQUIRE(call(producer,DRM_IOCTL_PRIME_HANDLE_TO_FD,&p)==0);
    original=p.fd;
    REQUIRE(original>=0);
    mapping=mmap(NULL,size,PROT_READ|PROT_WRITE,MAP_SHARED,original,0);
    REQUIRE(mapping!=MAP_FAILED);
    REQUIRE(sync_access(original,DMA_BUF_SYNC_START|DMA_BUF_SYNC_WRITE));
    for(size_t i=0;i<size;++i)((uint8_t*)mapping)[i]=pixel(i);
    REQUIRE(sync_access(original,DMA_BUF_SYNC_END|DMA_BUF_SYNC_WRITE));
    REQUIRE(munmap(mapping,size)==0);
    mapping=MAP_FAILED;
    struct drm_prime_handle in={.fd=original};
    REQUIRE(call(consumer,DRM_IOCTL_PRIME_FD_TO_HANDLE,&in)==0);
    imported=in.handle;
    REQUIRE(imported!=0);
    /* Destroy the producer handle and close its export before re-exporting
       via the other DRM file description. No producer mapping remains. */
    REQUIRE(gem_close(producer,source));
    source=0;
    REQUIRE(close(original)==0);
    original=-1;
    struct drm_prime_handle out={.handle=imported,.flags=DRM_CLOEXEC|DRM_RDWR,.fd=-1};
    REQUIRE(call(consumer,DRM_IOCTL_PRIME_HANDLE_TO_FD,&out)==0);
    exported=out.fd;
    REQUIRE(exported>=0);
    /* The dma-buf fd itself must now retain the backing after GEM close. */
    REQUIRE(gem_close(consumer,imported));
    imported=0;
    mapping=mmap(NULL,size,PROT_READ,MAP_SHARED,exported,0);
    REQUIRE(mapping!=MAP_FAILED);
    REQUIRE(sync_access(exported,DMA_BUF_SYNC_START|DMA_BUF_SYNC_READ));
    size_t mismatches=0;
    for(size_t i=0;i<size;++i)if(((uint8_t*)mapping)[i]!=pixel(i))++mismatches;
    REQUIRE(sync_access(exported,DMA_BUF_SYNC_END|DMA_BUF_SYNC_READ));
    REQUIRE(mismatches==0);
    printf("SUPRA_DRM_PRIME_BYTES=%zu\n",size);
    ok=true;
done:
    if(mapping!=MAP_FAILED)munmap(mapping,size);
    if(exported>=0)close(exported);
    if(original>=0)close(original);
    if(imported)gem_close(consumer,imported);
    if(source)gem_close(producer,source);
    return ok;
}

static bool signal_point(int fd,uint32_t handle,uint64_t point) {
    struct drm_syncobj_timeline_array a={.handles=(uintptr_t)&handle,.points=(uintptr_t)&point,.count_handles=1};
    return call(fd,DRM_IOCTL_SYNCOBJ_TIMELINE_SIGNAL,&a)==0;
}
static int wait_point(int fd,uint32_t handle,uint64_t point,int64_t delay) {
    struct timespec t;
    if(clock_gettime(CLOCK_MONOTONIC,&t)<0)return -1;
    struct drm_syncobj_timeline_wait w={.handles=(uintptr_t)&handle,.points=(uintptr_t)&point,
        .timeout_nsec=(int64_t)t.tv_sec*1000000000LL+t.tv_nsec+delay,.count_handles=1,
        .flags=DRM_SYNCOBJ_WAIT_FLAGS_WAIT_ALL|DRM_SYNCOBJ_WAIT_FLAGS_WAIT_FOR_SUBMIT};
    return call(fd,DRM_IOCTL_SYNCOBJ_TIMELINE_WAIT,&w);
}
static bool destroy_sync(int fd,uint32_t handle) {
    struct drm_syncobj_destroy d={.handle=handle};
    return call(fd,DRM_IOCTL_SYNCOBJ_DESTROY,&d)==0;
}
static bool timeline(int producer,int consumer) {
    bool ok=false;
    uint32_t source=0,imported=0;
    int fd=-1;
    struct drm_syncobj_create c={0};
    REQUIRE(call(producer,DRM_IOCTL_SYNCOBJ_CREATE,&c)==0);
    source=c.handle;
    REQUIRE(source!=0);
    REQUIRE(signal_point(producer,source,1));
    struct drm_syncobj_handle out={.handle=source,.fd=-1};
    REQUIRE(call(producer,DRM_IOCTL_SYNCOBJ_HANDLE_TO_FD,&out)==0);
    fd=out.fd;
    REQUIRE(fd>=0);
    struct drm_syncobj_handle in={.fd=fd};
    REQUIRE(call(consumer,DRM_IOCTL_SYNCOBJ_FD_TO_HANDLE,&in)==0);
    imported=in.handle;
    REQUIRE(imported!=0);
    REQUIRE(close(fd)==0);
    fd=-1;
    REQUIRE(wait_point(consumer,imported,1,100000000LL)==0);
    REQUIRE(wait_point(consumer,imported,2,50000000LL)<0&&errno==ETIME);
    printf("SUPRA_DRM_TIMELINE_UNSIGNALED_TIMEOUT=1\n");
    REQUIRE(signal_point(producer,source,2));
    REQUIRE(destroy_sync(producer,source));
    source=0;
    REQUIRE(wait_point(consumer,imported,2,100000000LL)==0);
    uint64_t point=0;
    struct drm_syncobj_timeline_array query={.handles=(uintptr_t)&imported,.points=(uintptr_t)&point,.count_handles=1};
    REQUIRE(call(consumer,DRM_IOCTL_SYNCOBJ_QUERY,&query)==0&&point==2);
    printf("SUPRA_DRM_TIMELINE_FINAL_POINT=%" PRIu64 "\n",point);
    ok=true;
done:
    if(fd>=0)close(fd);
    if(imported)destroy_sync(consumer,imported);
    if(source)destroy_sync(producer,source);
    return ok;
}

int main(int argc,char **argv) {
    if(argc!=2)return 2;
    int producer=open(argv[1],O_RDWR|O_CLOEXEC);
    if(producer<0)return 77;
    char name[64]={0};
    struct drm_version v={.name_len=sizeof name-1,.name=name};
    if(call(producer,DRM_IOCTL_VERSION,&v)<0||strcmp(name,"virtio_gpu")){close(producer);return 77;}
    printf("SUPRA_DRM_DRIVER=%s\n",name);
    int consumer=open(argv[1],O_RDWR|O_CLOEXEC);
    if(consumer<0){close(producer);return 1;}
    uint64_t dumb=0,prime=0,sync=0,time=0;
    if(!cap(producer,DRM_CAP_DUMB_BUFFER,&dumb)||!cap(producer,DRM_CAP_PRIME,&prime)||
       !cap(producer,DRM_CAP_SYNCOBJ,&sync)||!cap(producer,DRM_CAP_SYNCOBJ_TIMELINE,&time)){
        fprintf(stderr,"capability query failed\n");close(consumer);close(producer);return 1;
    }
    printf("SUPRA_DRM_CAPS=%" PRIu64 ":%" PRIu64 ":%" PRIu64 ":%" PRIu64 "\n",dumb,prime,sync,time);
    bool prime_available=dumb==1&&(prime&(DRM_PRIME_CAP_IMPORT|DRM_PRIME_CAP_EXPORT))==(DRM_PRIME_CAP_IMPORT|DRM_PRIME_CAP_EXPORT);
    bool timeline_available=sync==1&&time==1;
    bool p=prime_available&&prime_lifetime(producer,consumer);
    bool t=timeline_available&&timeline(producer,consumer);
    printf("SUPRA_DRM_PRIME=%s\n",p?"PASS":prime_available?"FAIL":"BLOCKED");
    printf("SUPRA_DRM_TIMELINE=%s\n",t?"PASS":timeline_available?"FAIL":"BLOCKED");
    close(consumer);close(producer);
    return p&&t?0:1;
}
