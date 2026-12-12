/* Test-only: actual linear virtio DRM DMA-BUF -> EGLImage -> GLES.
 * No host device, physical GPU, native fence FD or production adoption. */
#define _GNU_SOURCE
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES3/gl3.h>
#include <GLES2/gl2ext.h>
#include <drm.h>
#include <drm_mode.h>
#include <drm_fourcc.h>
#include <linux/dma-buf.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <unistd.h>

enum { W=64,H=32 };
static void require(int ok,const char *reason){
    if(!ok){fprintf(stderr,"SUPRA_EGL_DMABUF_ERROR=%s errno=%d EGL=%x GL=%x\n",reason,errno,eglGetError(),glGetError());exit(1);}
}
static int drm_call(int fd,unsigned long req,void *arg){
    int rc;do{rc=ioctl(fd,req,arg);}while(rc<0&&errno==EINTR);return rc;
}
static int has(const char *extensions,const char *name){
    if(!extensions)return 0;
    size_t len=strlen(name);
    const char *p=extensions;
    while((p=strstr(p,name))!=NULL){
        if((p==extensions||p[-1]==' ')&&(p[len]==' '||p[len]=='\0'))return 1;
        p+=len;
    }
    return 0;
}
static FILE *evidence;
static int blocked(const char *reason){
    fprintf(evidence,"SUPRA_EGL_DMABUF_BLOCKED=%s\n",reason);return 77;
}
static GLuint shader(GLenum kind,const char *text){
    GLuint s=glCreateShader(kind);glShaderSource(s,1,&text,NULL);glCompileShader(s);
    GLint ok;glGetShaderiv(s,GL_COMPILE_STATUS,&ok);require(ok,"shader");return s;
}
#include "dmabuf_scene.h"
int main(int argc,char **argv){
    int scene=argc==3&&!strcmp(argv[1],"--scene");
    int lease=argc==3&&!strcmp(argv[1],"--lease");
    evidence=scene?stderr:stdout;
    require(scene||lease||argc==2,"private virtio node or inherited fixture lease required");
    const char *mode=(lease||scene)?argv[2]:NULL;
    if(scene)require(!strcmp(mode,"both")||!strcmp(mode,"only-b"),"scene fixture mode");
    if(lease)require(!strcmp(mode,"xdg-lease")||!strcmp(mode,"explicit-sync")||
        !strcmp(mode,"persistent-1")||!strcmp(mode,"persistent-2")||
        !strcmp(mode,"multi-a")||!strcmp(mode,"multi-b"),"lease fixture mode");
    int producer=-1;
    if(!lease&&!scene){
        producer=open(argv[1],O_RDWR|O_CLOEXEC);require(producer>=0,"DRM open");
        char name[64]={0};struct drm_version version={.name_len=sizeof name-1,.name=name};
        require(drm_call(producer,DRM_IOCTL_VERSION,&version)==0&&!strcmp(name,"virtio_gpu"),"virtio device identity");
    }
    EGLDisplay display=eglGetDisplay(EGL_DEFAULT_DISPLAY);
    EGLint major,minor;
    if(display==EGL_NO_DISPLAY||!eglInitialize(display,&major,&minor))return blocked("EGL initialization");
    require(eglBindAPI(EGL_OPENGL_ES_API),"bind");
    const char *ext=eglQueryString(display,EGL_EXTENSIONS);
    if(!has(ext,"EGL_EXT_image_dma_buf_import")||!has(ext,"EGL_KHR_image_base"))return blocked("DMA-BUF EGLImage extension");
    const EGLint config_attrs[]={EGL_SURFACE_TYPE,EGL_PBUFFER_BIT,EGL_RENDERABLE_TYPE,EGL_OPENGL_ES3_BIT,EGL_RED_SIZE,8,EGL_GREEN_SIZE,8,EGL_BLUE_SIZE,8,EGL_ALPHA_SIZE,8,EGL_NONE};
    EGLConfig cfg;EGLint count=0;
    require(eglChooseConfig(display,config_attrs,&cfg,1,&count)&&count==1,"config");
    const EGLint ctx_attrs[]={EGL_CONTEXT_CLIENT_VERSION,3,EGL_NONE};
    EGLContext ctx=eglCreateContext(display,cfg,EGL_NO_CONTEXT,ctx_attrs);require(ctx!=EGL_NO_CONTEXT,"context");
    const EGLint surf_attrs[]={EGL_WIDTH,scene?SCENE_W:W,EGL_HEIGHT,H,EGL_NONE};
    EGLSurface surf=eglCreatePbufferSurface(display,cfg,surf_attrs);require(surf!=EGL_NO_SURFACE,"pbuffer");
    require(eglMakeCurrent(display,surf,surf,ctx),"current");
    const char *renderer=(const char*)glGetString(GL_RENDERER);
    require(renderer&&strstr(renderer,"llvmpipe"),"required software renderer");
    fprintf(evidence,"SUPRA_EGL_DMABUF_RENDERER=%s\n",renderer);
    if(!has((const char*)glGetString(GL_EXTENSIONS),"GL_OES_EGL_image"))return blocked("GL_OES_EGL_image");
    PFNEGLCREATEIMAGEKHRPROC create=(PFNEGLCREATEIMAGEKHRPROC)eglGetProcAddress("eglCreateImageKHR");
    PFNEGLDESTROYIMAGEKHRPROC destroy=(PFNEGLDESTROYIMAGEKHRPROC)eglGetProcAddress("eglDestroyImageKHR");
    PFNGLEGLIMAGETARGETTEXTURE2DOESPROC target=(PFNGLEGLIMAGETARGETTEXTURE2DOESPROC)eglGetProcAddress("glEGLImageTargetTexture2DOES");
    require(create&&destroy&&target,"extension functions");
    if(scene){
        compose_scene(display,create,destroy,target,!strcmp(mode,"both"));
        require(eglMakeCurrent(display,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT)&&eglDestroySurface(display,surf)&&eglDestroyContext(display,ctx)&&eglTerminate(display),"scene EGL cleanup");
        fprintf(evidence,"SUPRA_EGL_SCENE_COMPLETE=%s:3072\n",mode);
        return 0;
    }
    struct drm_mode_create_dumb dumb={.width=W,.height=H,.bpp=32};
    struct drm_prime_handle prime={.fd=-1};
    if(lease){
        prime.fd=STDIN_FILENO;dumb.pitch=W*4;dumb.size=W*H*4;
        require(lseek(prime.fd,0,SEEK_END)==(off_t)dumb.size&&lseek(prime.fd,0,SEEK_SET)==0,"exact inherited fixture extent");
        printf("SUPRA_EGL_LEASE_BEGIN=%s\n",mode);
    }else{
    require(drm_call(producer,DRM_IOCTL_MODE_CREATE_DUMB,&dumb)==0,"dumb");
    require(dumb.pitch>=W*4&&dumb.pitch<=4096&&dumb.size>=(uint64_t)dumb.pitch*H&&dumb.size<=8*1024*1024,"layout");
    prime.handle=dumb.handle;prime.flags=DRM_CLOEXEC|DRM_RDWR;
    require(drm_call(producer,DRM_IOCTL_PRIME_HANDLE_TO_FD,&prime)==0&&prime.fd>=0,"PRIME export");
    unsigned char *map=mmap(NULL,(size_t)dumb.size,PROT_READ|PROT_WRITE,MAP_SHARED,prime.fd,0);
    require(map!=MAP_FAILED,"map");
    struct dma_buf_sync access={.flags=DMA_BUF_SYNC_START|DMA_BUF_SYNC_WRITE};
    require(drm_call(prime.fd,DMA_BUF_IOCTL_SYNC,&access)==0,"CPU sync start");
    memset(map,0,(size_t)dumb.size);
    for(unsigned y=0;y<H;y++)for(unsigned x=0;x<W;x++){
        unsigned char *p=map+y*dumb.pitch+x*4;
        p[0]=(unsigned char)(x*5+y*7+3);
        p[1]=(unsigned char)(x*13+y*3+11);
        p[2]=(unsigned char)(x*3+y*17+29);
        p[3]=0;
    }
    access.flags=DMA_BUF_SYNC_END|DMA_BUF_SYNC_WRITE;
    require(drm_call(prime.fd,DMA_BUF_IOCTL_SYNC,&access)==0&&munmap(map,(size_t)dumb.size)==0,"CPU sync end");
    }
    EGLint attrs[]={EGL_WIDTH,W,EGL_HEIGHT,H,EGL_LINUX_DRM_FOURCC_EXT,DRM_FORMAT_XRGB8888,
        EGL_DMA_BUF_PLANE0_FD_EXT,prime.fd,EGL_DMA_BUF_PLANE0_OFFSET_EXT,0,EGL_DMA_BUF_PLANE0_PITCH_EXT,(EGLint)dumb.pitch,EGL_NONE};
    EGLImageKHR image=create(display,EGL_NO_CONTEXT,EGL_LINUX_DMA_BUF_EXT,NULL,attrs);
    if(image==EGL_NO_IMAGE_KHR){
        EGLint error=eglGetError();printf("SUPRA_EGL_DMABUF_IMPORT_ERROR=0x%x\n",error);
        close(prime.fd);if(producer>=0)close(producer);
        return blocked("linear virtio PRIME image import not supported");
    }
    /* EGL retains its own reference, never transfers ownership of the FD. */
    require(close(prime.fd)==0,"close producer dma-buf");
    if(!lease){
        struct drm_gem_close gem={.handle=dumb.handle};
        require(drm_call(producer,DRM_IOCTL_GEM_CLOSE,&gem)==0&&close(producer)==0,"retire producer");
    }
    GLuint source;glGenTextures(1,&source);glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,source);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_NEAREST);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_NEAREST);
    target(GL_TEXTURE_2D,image);require(glGetError()==GL_NO_ERROR,"bind EGLImage");
    require(destroy(display,image),"destroy EGLImage with texture sibling");
    const char *vs="#version 300 es\nvoid main(){vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));gl_Position=vec4(p*2.0-1.0,0,1);}";
    const char *fs="#version 300 es\nprecision highp float;uniform sampler2D source;out vec4 pixel;void main(){pixel=texelFetch(source,ivec2(gl_FragCoord.xy),0);}";
    GLuint v=shader(GL_VERTEX_SHADER,vs),s=shader(GL_FRAGMENT_SHADER,fs),prog=glCreateProgram();
    glAttachShader(prog,v);glAttachShader(prog,s);glLinkProgram(prog);GLint linked;glGetProgramiv(prog,GL_LINK_STATUS,&linked);
    require(linked,"program");glDeleteShader(v);glDeleteShader(s);glUseProgram(prog);glUniform1i(glGetUniformLocation(prog,"source"),0);
    GLuint vao;glGenVertexArrays(1,&vao);glBindVertexArray(vao);
    glViewport(0,0,W,H);glDisable(GL_DITHER);glDisable(GL_BLEND);glDrawArrays(GL_TRIANGLES,0,3);require(glGetError()==GL_NO_ERROR,"draw imported image");
    GLsync fence=glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE,0);require(fence!=NULL,"fence");
    GLenum waited=glClientWaitSync(fence,GL_SYNC_FLUSH_COMMANDS_BIT,5000000000ull);
    require(waited==GL_ALREADY_SIGNALED||waited==GL_CONDITION_SATISFIED,"fence wait");glDeleteSync(fence);
    unsigned char pixels[W*H*4];glReadPixels(0,0,W,H,GL_RGBA,GL_UNSIGNED_BYTE,pixels);require(glGetError()==GL_NO_ERROR,"readback");
    if(lease)printf("SUPRA_EGL_LEASE_PIXELS=%s:",mode);
    else printf("SUPRA_EGL_DMABUF_PIXELS=");
    for(size_t i=0;i<sizeof pixels;i++)printf("%02x",pixels[i]);
    putchar('\n');
    glBindTexture(GL_TEXTURE_2D,0);glDeleteTextures(1,&source);
    require(!glIsTexture(source),"texture retirement");
    glBindVertexArray(0);glDeleteVertexArrays(1,&vao);glUseProgram(0);glDeleteProgram(prog);
    require(glGetError()==GL_NO_ERROR,"cleanup");
    require(eglMakeCurrent(display,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT)&&eglDestroySurface(display,surf)&&eglDestroyContext(display,ctx)&&eglTerminate(display),"EGL cleanup");
    if(lease)printf("SUPRA_EGL_LEASE_COMPLETE=%s:%u:%u:%u\n",mode,dumb.pitch,W*H,1u);
    else printf("SUPRA_EGL_DMABUF_COMPLETE=%u:%u:%u\n",dumb.pitch,W*H,1u);
    return 0;
}
