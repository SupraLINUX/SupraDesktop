/* Test-only DRM timeline helpers. CPU signals, not GPU fences. */
#ifndef SUPRA_DMABUF_SYNCOBJ_H
#define SUPRA_DMABUF_SYNCOBJ_H
#include <time.h>
#define ACQUIRE_POINT UINT64_C(4294967298)
#define RELEASE_POINT UINT64_C(4294967299)
static inline bool point_signal(int fd,uint32_t handle,uint64_t point) {
    struct drm_syncobj_timeline_array a={.handles=(uintptr_t)&handle,.points=(uintptr_t)&point,.count_handles=1};
    return drm_call(fd,DRM_IOCTL_SYNCOBJ_TIMELINE_SIGNAL,&a)==0;
}
static inline int point_wait(int fd,uint32_t handle,uint64_t point,int64_t delay) {
    struct timespec t;
    if(clock_gettime(CLOCK_MONOTONIC,&t)<0)return -1;
    struct drm_syncobj_timeline_wait w={.handles=(uintptr_t)&handle,.points=(uintptr_t)&point,
        .timeout_nsec=(int64_t)t.tv_sec*1000000000LL+t.tv_nsec+delay,.count_handles=1,
        .flags=DRM_SYNCOBJ_WAIT_FLAGS_WAIT_ALL|DRM_SYNCOBJ_WAIT_FLAGS_WAIT_FOR_SUBMIT};
    return drm_call(fd,DRM_IOCTL_SYNCOBJ_TIMELINE_WAIT,&w);
}
static inline bool point_destroy(int fd,uint32_t handle) {
    struct drm_syncobj_destroy d={.handle=handle};
    return drm_call(fd,DRM_IOCTL_SYNCOBJ_DESTROY,&d)==0;
}
#endif
