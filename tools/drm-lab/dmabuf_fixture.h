/* CI-only controlled, single-plane linear XRGB8888 fixture. */
#ifndef SUPRA_DMABUF_FIXTURE_H
#define SUPRA_DMABUF_FIXTURE_H
#include <drm.h>
#include <drm_mode.h>
#include <drm_fourcc.h>
#include <linux/dma-buf.h>
#include <errno.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <unistd.h>

enum { WIDTH=64, HEIGHT=32, MAX_BYTES=8*1024*1024 };
enum lab_case { ASYNC_CREATE, IMMEDIATE_CREATE, BAD_STRIDE, SURFACE_COMMIT, XDG_LEASE, EXPLICIT_SYNC, XDG_PERSISTENT, MULTI_A, MULTI_B };
static inline const char *case_name(enum lab_case c) {
    return c==ASYNC_CREATE?"async":c==IMMEDIATE_CREATE?"immediate":c==BAD_STRIDE?"bad-stride":c==SURFACE_COMMIT?"surface-commit":c==XDG_LEASE?"xdg-lease":c==EXPLICIT_SYNC?"explicit-sync":c==XDG_PERSISTENT?"xdg-persistent":c==MULTI_A?"multi-a":"multi-b";
}
static inline bool multi(enum lab_case c) { return c==MULTI_A||c==MULTI_B; }
static inline bool has_xdg(enum lab_case c) { return c==XDG_LEASE||c==EXPLICIT_SYNC||c==XDG_PERSISTENT||multi(c); }
static inline int drm_call(int fd,unsigned long request,void *arg) {
    int rc;
    do {rc=ioctl(fd,request,arg);} while(rc<0&&errno==EINTR);
    return rc;
}
static inline bool close_gem(int fd,uint32_t handle) {
    struct drm_gem_close c={.handle=handle};
    return drm_call(fd,DRM_IOCTL_GEM_CLOSE,&c)==0;
}
static inline bool sync_cpu(int fd,uint64_t flags) {
    struct dma_buf_sync s={.flags=flags};
    return drm_call(fd,DMA_BUF_IOCTL_SYNC,&s)==0;
}
static inline uint8_t pattern(size_t offset,enum lab_case c) {
    return (uint8_t)((offset*37u+offset/7u+19u+(unsigned)c*53u)&255u);
}
static inline uint8_t persistent_pattern(size_t offset,unsigned round) {
    return (uint8_t)(pattern(offset,XDG_PERSISTENT)+((round-1u)*73u));
}
int client_run(int socket,const char *node,enum lab_case mode);
#endif
