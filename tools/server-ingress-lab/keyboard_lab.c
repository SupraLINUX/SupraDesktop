/* Private controlled wl_seat v1 keyboard-only transport. No device access. */
#define _GNU_SOURCE
#include "keyboard_lab.h"
#include <xkbcommon/xkbcommon.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

static struct wl_resource *slots[2];

static void destroyed(struct wl_resource *resource) {
    for (unsigned i=0;i<2;i++) if (slots[i]==resource) slots[i]=NULL;
}

static int keymap_fd(uint32_t *size) {
    struct xkb_context *ctx=xkb_context_new(XKB_CONTEXT_NO_DEFAULT_INCLUDES|XKB_CONTEXT_NO_ENVIRONMENT_NAMES);
    if (!ctx) return -1;
    struct xkb_rule_names names={.rules="evdev",.model="pc105",.layout="us",.variant="",.options=""};
    struct xkb_keymap *map=NULL;
    if (xkb_context_include_path_append(ctx,"/usr/share/X11/xkb"))
        map=xkb_keymap_new_from_names(ctx,&names,XKB_KEYMAP_COMPILE_NO_FLAGS);
    if (!map) { xkb_context_unref(ctx);return -1; }
    /* The synthetic Rust probe uses Shift mask 1; verify the actual map. */
    char *text=NULL;
    if (xkb_keymap_mod_get_index(map,XKB_MOD_NAME_SHIFT)==0)
        text=xkb_keymap_get_as_string(map,XKB_KEYMAP_FORMAT_TEXT_V1);
    xkb_keymap_unref(map);xkb_context_unref(ctx);
    if (!text) return -1;
    size_t len=strlen(text)+1;
    int fd=-1;
    if (len<=1024*1024) {
        fd=memfd_create("supra-lab-keymap",MFD_CLOEXEC|MFD_ALLOW_SEALING);
        if (fd>=0) {
            size_t offset=0;
            while (offset<len) {
                ssize_t n=write(fd,text+offset,len-offset);
                if (n<0&&errno==EINTR) continue;
                if (n<=0) break;
                offset+=(size_t)n;
            }
            if (offset!=len||fcntl(fd,F_ADD_SEALS,F_SEAL_SHRINK|F_SEAL_GROW|F_SEAL_WRITE|F_SEAL_SEAL)<0) {
                close(fd);fd=-1;
            }
        }
    }
    free(text);
    if (fd>=0) *size=(uint32_t)len;
    return fd;
}

static void get_keyboard(struct wl_client *client,struct wl_resource *seat,uint32_t id) {
    unsigned free_slot=2;
    for (unsigned i=0;i<2;i++) {
        if (slots[i]&&wl_resource_get_client(slots[i])==client) {
            wl_resource_post_error(seat,0,"One keyboard per controlled client");return;
        }
        if (!slots[i]) free_slot=i;
    }
    if (free_slot==2) { wl_resource_post_error(seat,0,"Lab keyboard capacity");return; }
    uint32_t size=0;
    int fd=keymap_fd(&size);
    if (fd<0) { wl_resource_post_error(seat,0,"Lab keymap unavailable");return; }
    struct wl_resource *k=wl_resource_create(client,&wl_keyboard_interface,1,id);
    if (!k) { close(fd);wl_client_post_no_memory(client);return; }
    slots[free_slot]=k;
    wl_resource_set_implementation(k,NULL,NULL,destroyed);
    wl_keyboard_send_keymap(k,WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1,fd,size);
    close(fd);
}
static void unsupported(struct wl_client *c,struct wl_resource *r,uint32_t id) {
    (void)c;(void)id;wl_resource_post_error(r,0,"Capability not advertised");
}
static const struct wl_seat_interface seat_impl={.get_pointer=unsupported,.get_keyboard=get_keyboard,.get_touch=unsupported};
static void bind_seat(struct wl_client *c,void *data,uint32_t version,uint32_t id) {
    (void)data;(void)version;
    struct wl_resource *r=wl_resource_create(c,&wl_seat_interface,1,id);
    if (!r) { wl_client_post_no_memory(c);return; }
    wl_resource_set_implementation(r,&seat_impl,NULL,NULL);
    wl_seat_send_capabilities(r,WL_SEAT_CAPABILITY_KEYBOARD);
}
bool keyboard_lab_init(struct wl_display *display) {
    return wl_global_create(display,&wl_seat_interface,1,NULL,bind_seat)!=NULL;
}

/* Parse only bounded decimal fields from the private Rust pipe. */
static bool numbers(const char *p,uint32_t *values,size_t *count) {
    *count=0;
    while (*p==' ') {
        p++;
        if (*count==256||*p<'0'||*p>'9') return false;
        char *end;
        errno=0;
        unsigned long v=strtoul(p,&end,10);
        if (errno||v>UINT32_MAX) return false;
        values[(*count)++]=(uint32_t)v;
        p=end;
    }
    return !strcmp(p,"\n");
}
bool keyboard_lab_send(struct wl_display *display,struct wl_resource *surface,char kind,const char *args) {
    if (!surface) return false;
    struct wl_resource *k=NULL;
    for (unsigned i=0;i<2;i++) if (slots[i]&&wl_resource_get_client(slots[i])==wl_resource_get_client(surface)) k=slots[i];
    if (!k) return false;
    uint32_t values[256];size_t n;
    if (!numbers(args,values,&n)) return false;
    switch(kind) {
    case 'E': {
        struct wl_array keys;
        wl_array_init(&keys);
        for (size_t i=0;i<n;i++) {
            if (values[i]==0||values[i]>767||(i&&values[i]<=values[i-1])) { wl_array_release(&keys);return false; }
            uint32_t *key=wl_array_add(&keys,sizeof *key);
            if (!key) { wl_array_release(&keys);return false; }
            *key=values[i];
        }
        wl_keyboard_send_enter(k,wl_display_next_serial(display),surface,&keys);
        wl_array_release(&keys);return true;
    }
    case 'L':
        if (n!=0) return false;
        wl_keyboard_send_leave(k,wl_display_next_serial(display),surface);return true;
    case 'K': {
        if (n!=2||values[0]==0||values[0]>767||values[1]>1) return false;
        struct timespec ts;
        if (clock_gettime(CLOCK_MONOTONIC,&ts)!=0) return false;
        uint32_t ms=(uint32_t)((uint64_t)ts.tv_sec*1000+ts.tv_nsec/1000000);
        wl_keyboard_send_key(k,wl_display_next_serial(display),ms,values[0],values[1]);return true;
    }
    case 'M':
        if (n!=4) return false;
        wl_keyboard_send_modifiers(k,wl_display_next_serial(display),values[0],values[1],values[2],values[3]);return true;
    default:return false;
    }
}
