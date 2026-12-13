/* Disposable offscreen GLES3 API probe. No host display or device access.
 * Original fixture code, not a production renderer or Rust FFI dependency. */
#include <EGL/egl.h>
#include <GLES3/gl3.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { W=96, H=32, MAX_SIDE=256, MAX_LAYERS=8 };
static void check(int ok,const char *why){
    if(!ok){fprintf(stderr,"EGL_LAB_FAIL %s EGL=%x GL=%x\n",why,eglGetError(),glGetError());exit(1);}
}
static uint32_t word(FILE *f){
    unsigned char b[4];check(fread(b,1,4,f)==4,"short word");
    return (uint32_t)b[0]|(uint32_t)b[1]<<8|(uint32_t)b[2]<<16|(uint32_t)b[3]<<24;
}
static GLuint shader(GLenum type,const char *source){
    GLuint s=glCreateShader(type);glShaderSource(s,1,&source,NULL);glCompileShader(s);
    GLint ok=0;glGetShaderiv(s,GL_COMPILE_STATUS,&ok);
    if(!ok){char log[4096];glGetShaderInfoLog(s,sizeof log,NULL,log);fprintf(stderr,"%s\n",log);}
    check(ok,"shader compile");return s;
}
static GLuint texture(int w,int h,const void *data){
    GLuint t;glGenTextures(1,&t);glBindTexture(GL_TEXTURE_2D,t);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
    glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA8UI,w,h,0,GL_RGBA_INTEGER,GL_UNSIGNED_BYTE,data);
    check(glGetError()==GL_NO_ERROR,"integer texture");return t;
}
static const char *vs="#version 300 es\n"
    "void main(){vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));"
    "gl_Position=vec4(p*2.0-1.0,0,1);}";
static const char *fs="#version 300 es\n"
    "precision highp int;precision highp usampler2D;\n"
    "uniform usampler2D previous;uniform usampler2D source;"
    "uniform ivec2 origin;uniform ivec2 extent;uniform int alpha;"
    "layout(location=0) out uvec4 result;"
    "void main(){ivec2 p=ivec2(gl_FragCoord.xy);ivec2 q=p-origin;"
    "uvec4 d=texelFetch(previous,p,0);"
    "if(any(lessThan(q,ivec2(0)))||any(greaterThanEqual(q,extent))){result=d;return;}"
    "uvec4 raw=texelFetch(source,q,0);uint a=alpha==0?255u:raw.a;"
    "uvec4 s=uvec4(min(raw.bgr,uvec3(a)),a);"
    "result=min(s+(d*(255u-a)+127u)/255u,uvec4(255u));}";
#ifdef SUPRA_FUSED_OPTICAL
#include "fused_optical.h"
#endif
static uint32_t render(const char *input,const char *output,GLuint prog,const GLuint dst[2],const GLuint fbo[2],
                       const char *directory,unsigned frame
#ifdef SUPRA_FUSED_OPTICAL
                       ,FusedOptics *optics
#endif
                       ){
#ifndef SUPRA_FUSED_OPTICAL
    (void)directory;(void)frame;
#endif
    glUseProgram(prog);
    FILE *in=fopen(input,"rb");check(in!=NULL,"input");
    check(word(in)==0x314c4753u,"format");uint32_t count=word(in);check(count<=MAX_LAYERS,"layer bound");
    glBindFramebuffer(GL_FRAMEBUFFER,fbo[0]);const GLuint black[]={0,0,0,255};glClearBufferuiv(GL_COLOR,0,black);
    int current=0;
    for(uint32_t i=0;i<count;i++){
        uint32_t ux=word(in),uy=word(in),w=word(in),h=word(in),alpha=word(in);
        check(ux<=W&&uy<=H&&w>0&&w<=MAX_SIDE&&h>0&&h<=MAX_SIDE&&alpha<=1,"placement bound");
        size_t bytes=(size_t)w*h*4;unsigned char *raw=malloc(bytes);check(raw!=NULL,"allocation");
        check(fread(raw,1,bytes,in)==bytes,"short pixels");
        glActiveTexture(GL_TEXTURE1);GLuint src=texture((int)w,(int)h,raw);free(raw);
        glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,dst[current]);
        glBindFramebuffer(GL_FRAMEBUFFER,fbo[1-current]);
        glUniform2i(glGetUniformLocation(prog,"origin"),(int)ux,(int)uy);
        glUniform2i(glGetUniformLocation(prog,"extent"),(int)w,(int)h);
        glUniform1i(glGetUniformLocation(prog,"alpha"),(int)alpha);
        glDrawArrays(GL_TRIANGLES,0,3);check(glGetError()==GL_NO_ERROR,"draw");
        glDeleteTextures(1,&src);check(!glIsTexture(src),"source texture still live");current=1-current;
    }
    check(fgetc(in)==EOF&&!ferror(in)&&fclose(in)==0,"trailing input");
#ifdef SUPRA_FUSED_OPTICAL
    fused_draw(optics,dst[current],directory,frame);
#endif
    GLsync fence=glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE,0);check(fence!=NULL,"fence");
    GLenum waited=glClientWaitSync(fence,GL_SYNC_FLUSH_COMMANDS_BIT,5000000000ull);
    check(waited==GL_ALREADY_SIGNALED||waited==GL_CONDITION_SATISFIED,"fence wait");glDeleteSync(fence);
    glBindFramebuffer(GL_FRAMEBUFFER,fbo[current]);
    GLuint words[W*H*4];unsigned char bytes[W*H*4];
    glReadPixels(0,0,W,H,GL_RGBA_INTEGER,GL_UNSIGNED_INT,words);
    check(glGetError()==GL_NO_ERROR,"readback");
    for(size_t i=0;i<sizeof bytes;i++){check(words[i]<=255,"readback range");bytes[i]=(unsigned char)words[i];}
    FILE *out=fopen(output,"wb");check(out!=NULL,"output");
    check(fwrite(bytes,1,sizeof bytes,out)==sizeof bytes&&fclose(out)==0,"write");
    fprintf(stderr,"EGL_LAB_COMPLETE %u %zu\n",count,sizeof bytes);
    return count;
}
int main(int argc,char **argv){
    int persistent=argc==3&&strcmp(argv[1],"--session")==0;
    check(persistent||(argc>=3&&argc<=129&&(argc%2)==1),"one to 64 input/output pairs or private session required");
#ifdef SUPRA_FUSED_OPTICAL
    check(persistent,"fused mode requires a private session");
#endif
    EGLDisplay d=eglGetDisplay(EGL_DEFAULT_DISPLAY);check(d!=EGL_NO_DISPLAY,"display");
    EGLint major=0,minor=0;check(eglInitialize(d,&major,&minor),"initialize");
    check(eglBindAPI(EGL_OPENGL_ES_API),"bind API");
    const EGLint config_attrs[]={EGL_SURFACE_TYPE,EGL_PBUFFER_BIT,EGL_RENDERABLE_TYPE,EGL_OPENGL_ES3_BIT,
        EGL_RED_SIZE,8,EGL_GREEN_SIZE,8,EGL_BLUE_SIZE,8,EGL_NONE};
    EGLConfig cfg;EGLint n=0;check(eglChooseConfig(d,config_attrs,&cfg,1,&n)&&n==1,"config");
    const EGLint ctx_attrs[]={EGL_CONTEXT_CLIENT_VERSION,3,EGL_NONE};
    EGLContext ctx=eglCreateContext(d,cfg,EGL_NO_CONTEXT,ctx_attrs);check(ctx!=EGL_NO_CONTEXT,"context");
    const EGLint surf_attrs[]={EGL_WIDTH,W,EGL_HEIGHT,H,EGL_NONE};
    EGLSurface surf=eglCreatePbufferSurface(d,cfg,surf_attrs);check(surf!=EGL_NO_SURFACE,"pbuffer");
    check(eglMakeCurrent(d,surf,surf,ctx),"make current");
    fprintf(stderr,"EGL_LAB_RENDERER %s | %s | %s\n",glGetString(GL_VENDOR),glGetString(GL_RENDERER),glGetString(GL_VERSION));
    GLuint v=shader(GL_VERTEX_SHADER,vs),s=shader(GL_FRAGMENT_SHADER,fs),prog=glCreateProgram();
    glAttachShader(prog,v);glAttachShader(prog,s);glLinkProgram(prog);
    GLint linked=0;glGetProgramiv(prog,GL_LINK_STATUS,&linked);check(linked,"link");
    glDeleteShader(v);glDeleteShader(s);glUseProgram(prog);
    glUniform1i(glGetUniformLocation(prog,"previous"),0);glUniform1i(glGetUniformLocation(prog,"source"),1);
    GLuint vao;glGenVertexArrays(1,&vao);glBindVertexArray(vao);
    glDisable(GL_BLEND);glDisable(GL_DITHER);glViewport(0,0,W,H);
    glPixelStorei(GL_UNPACK_ALIGNMENT,1);glPixelStorei(GL_PACK_ALIGNMENT,1);
    GLuint dst[2]={texture(W,H,NULL),texture(W,H,NULL)},fbo[2];
    glGenFramebuffers(2,fbo);
    for(int i=0;i<2;i++){
        glBindFramebuffer(GL_FRAMEBUFFER,fbo[i]);glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,dst[i],0);
        check(glCheckFramebufferStatus(GL_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE,"framebuffer");
    }
    const char *extensions=eglQueryString(d,EGL_EXTENSIONS);
    check(extensions!=NULL,"EGL extensions");
    fprintf(stderr,"EGL_LAB_EXTENSIONS %s\n",extensions);
#ifdef SUPRA_FUSED_OPTICAL
    FusedOptics optics={0};fused_init(&optics);
#endif
    unsigned frames=0,layers=0;
    if(persistent){
        puts("READY");check(fflush(stdout)==0,"ready flush");
        char line[32],input[4096],output[4096];
        for(;;){
            check(fgets(line,sizeof line,stdin)!=NULL,"session ended without stop");
            if(strcmp(line,"STOP\n")==0)break;
            check(frames<64,"frame bound");
            char expected[32];snprintf(expected,sizeof expected,"FRAME %u\n",frames+1);
            check(strcmp(line,expected)==0,"unexpected frame sequence");
            int a=snprintf(input,sizeof input,"%s/egl-input-%u.bin",argv[2],frames+1);
            int b=snprintf(output,sizeof output,"%s/egl-frame-%u.rgba",argv[2],frames+1);
            check(a>0&&(size_t)a<sizeof input&&b>0&&(size_t)b<sizeof output,"path bound");
            layers+=render(input,output,prog,dst,fbo,argv[2],frames+1
#ifdef SUPRA_FUSED_OPTICAL
                           ,&optics
#endif
                           );frames++;
            check(glIsTexture(dst[0])&&glIsTexture(dst[1])&&glIsFramebuffer(fbo[0])&&glIsFramebuffer(fbo[1]),"persistent targets lost");
            printf("DONE %u\n",frames);check(fflush(stdout)==0,"frame flush");
        }
    }
#ifndef SUPRA_FUSED_OPTICAL
    else for(int i=1;i<argc;i+=2){
        layers+=render(argv[i],argv[i+1],prog,dst,fbo,NULL,frames+1);frames++;
        check(glIsTexture(dst[0])&&glIsTexture(dst[1])&&glIsFramebuffer(fbo[0])&&glIsFramebuffer(fbo[1]),"persistent targets lost");
    }
#else
    check(frames==8,"fused frame count");fused_retire(&optics);
#endif
    glBindFramebuffer(GL_FRAMEBUFFER,0);glBindVertexArray(0);glUseProgram(0);
    glDeleteFramebuffers(2,fbo);glDeleteTextures(2,dst);glDeleteVertexArrays(1,&vao);glDeleteProgram(prog);
    check(!glIsFramebuffer(fbo[0])&&!glIsFramebuffer(fbo[1])&&!glIsTexture(dst[0])&&!glIsTexture(dst[1])&&
          !glIsVertexArray(vao)&&!glIsProgram(prog),"GL objects not retired");
    check(glGetError()==GL_NO_ERROR,"cleanup");
    check(eglMakeCurrent(d,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT),"unbind");
    check(eglDestroySurface(d,surf)&&eglDestroyContext(d,ctx)&&eglTerminate(d),"EGL cleanup");
    fprintf(stderr,"EGL_LAB_CONTEXT_CLEAN %u %u %u\n",frames,layers,frames);
    if(persistent){puts("CLEAN");check(fflush(stdout)==0,"cleanup flush");}
    return 0;
}
