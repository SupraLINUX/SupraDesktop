/* Validate the actual received keymap and log decoded callback arguments. */
#define _GNU_SOURCE
#include "keyboard_client.h"
#include <xkbcommon/xkbcommon.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>
#include <string.h>

static bool keymap_ok;
static void require(bool ok,const char *reason) {
    if (!ok) { fprintf(stderr,"Keyboard fixture: %s\n",reason);exit(EXIT_FAILURE); }
}
static void keymap(void *data,struct wl_keyboard *k,uint32_t format,int32_t fd,uint32_t size) {
    (void)data;(void)k;
    struct stat st;
    require(!keymap_ok&&format==WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1&&size>1&&size<=1024*1024,"invalid keymap format/size");
    require(fstat(fd,&st)==0&&st.st_size==(off_t)size,"wrong keymap fd size");
    const char *bytes=mmap(NULL,size,PROT_READ,MAP_PRIVATE,fd,0);
    close(fd);
    require(bytes!=MAP_FAILED,"keymap mmap");
    require(bytes[size-1]=='\0'&&memchr(bytes,'\0',size-1)==NULL,"keymap NUL boundary");
    struct xkb_context *ctx=xkb_context_new(XKB_CONTEXT_NO_DEFAULT_INCLUDES|XKB_CONTEXT_NO_ENVIRONMENT_NAMES);
    require(ctx!=NULL,"XKB context");
    struct xkb_keymap *map=xkb_keymap_new_from_string(ctx,bytes,XKB_KEYMAP_FORMAT_TEXT_V1,XKB_KEYMAP_COMPILE_NO_FLAGS);
    require(map!=NULL,"unparseable XKB v1 keymap");
    require(xkb_keymap_mod_get_index(map,XKB_MOD_NAME_SHIFT)==0,"unexpected Shift mask");
    struct xkb_state *state=xkb_state_new(map);
    require(state!=NULL,"XKB state");
    xkb_state_update_key(state,42+8,XKB_KEY_DOWN);
    require(xkb_state_serialize_mods(state,XKB_STATE_MODS_DEPRESSED)==1&&
            xkb_state_key_get_one_sym(state,30+8)==XKB_KEY_A,"fixture key mapping differs");
    xkb_state_unref(state);xkb_keymap_unref(map);xkb_context_unref(ctx);
    /* Private lab only: compare the exact received keymap bytes across
     * the two independent Wayland connections, not just its size. */
    const char *capture=getenv("SUPRA_LAB_CAPTURE_KEYMAP");
    if(capture){
        FILE *f=fopen(capture,"wbx");
        require(f!=NULL,"keymap capture");
        require(fwrite(bytes,1,size,f)==size&&fclose(f)==0,"keymap capture write");
    }
    require(munmap((void *)bytes,size)==0,"keymap munmap");
    keymap_ok=true;
    fprintf(stderr,"SUPRA_KEYMAP_OK %u\n",size);
}
static void enter(void *data,struct wl_keyboard *k,uint32_t serial,struct wl_surface *surface,struct wl_array *keys) {
    (void)data;(void)k;
    require(keymap_ok&&keys->size%sizeof(uint32_t)==0&&keys->size<=256*sizeof(uint32_t),"invalid enter");
    fprintf(stderr,"SUPRA_KEY_E %u %u",serial,wl_proxy_get_id((struct wl_proxy *)surface));
    uint32_t *key;
    wl_array_for_each(key,keys) fprintf(stderr," %u",*key);
    fputc('\n',stderr);
}
static void leave(void *data,struct wl_keyboard *k,uint32_t serial,struct wl_surface *surface) {
    (void)data;(void)k;
    fprintf(stderr,"SUPRA_KEY_L %u %u\n",serial,wl_proxy_get_id((struct wl_proxy *)surface));
}
static void key(void *data,struct wl_keyboard *k,uint32_t serial,uint32_t time,uint32_t code,uint32_t state) {
    (void)data;(void)k;(void)time;
    fprintf(stderr,"SUPRA_KEY_K %u %u %u\n",serial,code,state);
}
static void modifiers(void *data,struct wl_keyboard *k,uint32_t serial,uint32_t depressed,uint32_t latched,uint32_t locked,uint32_t group) {
    (void)data;(void)k;
    fprintf(stderr,"SUPRA_KEY_M %u %u %u %u %u\n",serial,depressed,latched,locked,group);
}
static const struct wl_keyboard_listener listener={.keymap=keymap,.enter=enter,.leave=leave,.key=key,.modifiers=modifiers};
struct wl_keyboard *keyboard_client_bind(struct wl_seat *seat) {
    struct wl_keyboard *keyboard=wl_seat_get_keyboard(seat);
    if (keyboard) require(wl_keyboard_add_listener(keyboard,&listener,NULL)==0,"keyboard listener");
    return keyboard;
}
