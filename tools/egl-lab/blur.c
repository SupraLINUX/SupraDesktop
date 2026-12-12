/* Original private FP32 separable Gaussian experiment. No production code. */
#include <EGL/egl.h>
#include <GLES3/gl3.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>

enum {W=96,H=32,MAX_TAPS=73};
static void require(int ok,const char *reason){
    if(!ok){fprintf(stderr,"BLUR_FAIL %s EGL=%x GL=%x\n",reason,eglGetError(),glGetError());exit(1);}
}
static GLuint shader(GLenum kind,const char *source){
    GLuint s=glCreateShader(kind);glShaderSource(s,1,&source,NULL);glCompileShader(s);
    GLint ok=0;glGetShaderiv(s,GL_COMPILE_STATUS,&ok);
    if(!ok){char log[2048];glGetShaderInfoLog(s,sizeof log,NULL,log);fprintf(stderr,"%s\n",log);}
    require(ok,"shader");return s;
}
static GLuint texture(const float *pixels){
    GLuint t;glGenTextures(1,&t);glBindTexture(GL_TEXTURE_2D,t);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_NEAREST);
    glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA32F,W,H,0,GL_RGBA,GL_FLOAT,pixels);
    require(glGetError()==GL_NO_ERROR,"float texture");return t;
}
static const char *vs="#version 300 es\nvoid main(){vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));gl_Position=vec4(p*2.0-1.0,0,1);}";
static const char *fs="#version 300 es\nprecision highp float;precision highp int;precision highp sampler2D;"
    "uniform sampler2D source;uniform int radius;uniform ivec2 direction;uniform float weights[73];"
    "layout(location=0) out vec4 pixel;"
    "void main(){ivec2 p=ivec2(gl_FragCoord.xy);vec3 value=vec3(0.0);"
    "for(int i=-36;i<=36;i++){if(i < -radius || i > radius)continue;"
    "ivec2 q=clamp(p+i*direction,ivec2(0),textureSize(source,0)-ivec2(1));"
    "value+=texelFetch(source,q,0).rgb*weights[i+radius];}"
    "pixel=vec4(clamp(value,0.0,1.0),1.0);}";
int main(int argc,char **argv){
    require(argc>=3&&argc<=33&&argc%2==1,"input/output pairs");
    EGLDisplay d=eglGetDisplay(EGL_DEFAULT_DISPLAY);EGLint major,minor;
    require(d!=EGL_NO_DISPLAY&&eglInitialize(d,&major,&minor)&&eglBindAPI(EGL_OPENGL_ES_API),"EGL");
    EGLint conf[]={EGL_SURFACE_TYPE,EGL_PBUFFER_BIT,EGL_RENDERABLE_TYPE,EGL_OPENGL_ES3_BIT,EGL_RED_SIZE,8,EGL_GREEN_SIZE,8,EGL_BLUE_SIZE,8,EGL_NONE};
    EGLConfig cfg;EGLint n=0;require(eglChooseConfig(d,conf,&cfg,1,&n)&&n==1,"config");
    EGLint ctx_attrs[]={EGL_CONTEXT_CLIENT_VERSION,3,EGL_NONE};
    EGLContext ctx=eglCreateContext(d,cfg,EGL_NO_CONTEXT,ctx_attrs);require(ctx!=EGL_NO_CONTEXT,"context");
    EGLint surf_attrs[]={EGL_WIDTH,W,EGL_HEIGHT,H,EGL_NONE};
    EGLSurface surf=eglCreatePbufferSurface(d,cfg,surf_attrs);require(surf!=EGL_NO_SURFACE&&eglMakeCurrent(d,surf,surf,ctx),"surface");
    const char *renderer=(const char*)glGetString(GL_RENDERER);
    require(renderer&&strstr(renderer,"llvmpipe"),"software renderer");
    fprintf(stderr,"BLUR_RENDERER %s\n",renderer);
    const char *ext=(const char*)glGetString(GL_EXTENSIONS);
    require(ext&&strstr(ext,"GL_EXT_color_buffer_float"),"FP32 color attachment");
    GLuint v=shader(GL_VERTEX_SHADER,vs),s=shader(GL_FRAGMENT_SHADER,fs),prog=glCreateProgram();
    glAttachShader(prog,v);glAttachShader(prog,s);glLinkProgram(prog);
    GLint linked=0;glGetProgramiv(prog,GL_LINK_STATUS,&linked);require(linked,"link");
    glDeleteShader(v);glDeleteShader(s);glUseProgram(prog);
    glUniform1i(glGetUniformLocation(prog,"source"),0);
    GLuint vao;glGenVertexArrays(1,&vao);glBindVertexArray(vao);
    glDisable(GL_BLEND);glDisable(GL_DITHER);glViewport(0,0,W,H);
    GLuint temp[2]={texture(NULL),texture(NULL)},fbo[2];glGenFramebuffers(2,fbo);
    for(int i=0;i<2;i++){
        glBindFramebuffer(GL_FRAMEBUFFER,fbo[i]);glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,temp[i],0);
        require(glCheckFramebufferStatus(GL_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE,"FP32 framebuffer");
    }
    for(int i=1;i<argc;i+=2){
        FILE *in=fopen(argv[i],"rb");require(in!=NULL,"input");
        uint32_t count;float weights[MAX_TAPS],pixels[W*H*4];
        require(fread(&count,sizeof count,1,in)==1&&count>0&&count<=MAX_TAPS&&count%2==1,"tap bound");
        require(fread(weights,sizeof(float),count,in)==count&&fread(pixels,sizeof(float),W*H*4,in)==W*H*4&&fgetc(in)==EOF&&!ferror(in)&&fclose(in)==0,"fixture extent");
        for(unsigned j=0;j<count;j++)require(isfinite(weights[j])&&weights[j]>=0.0f&&weights[j]<=1.0f,"weight");
        glActiveTexture(GL_TEXTURE0);GLuint source=texture(pixels);
        glUniform1i(glGetUniformLocation(prog,"radius"),(GLint)(count/2));
        glUniform1fv(glGetUniformLocation(prog,"weights[0]"),(GLsizei)count,weights);
        glBindFramebuffer(GL_FRAMEBUFFER,fbo[0]);glUniform2i(glGetUniformLocation(prog,"direction"),1,0);
        glDrawArrays(GL_TRIANGLES,0,3);require(glGetError()==GL_NO_ERROR,"horizontal");
        glBindTexture(GL_TEXTURE_2D,temp[0]);glBindFramebuffer(GL_FRAMEBUFFER,fbo[1]);glUniform2i(glGetUniformLocation(prog,"direction"),0,1);
        glDrawArrays(GL_TRIANGLES,0,3);require(glGetError()==GL_NO_ERROR,"vertical");
        GLsync fence=glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE,0);require(fence!=NULL,"fence");
        GLenum wait=glClientWaitSync(fence,GL_SYNC_FLUSH_COMMANDS_BIT,5000000000ull);
        require(wait==GL_ALREADY_SIGNALED||wait==GL_CONDITION_SATISFIED,"fence wait");glDeleteSync(fence);
        glReadPixels(0,0,W,H,GL_RGBA,GL_FLOAT,pixels);require(glGetError()==GL_NO_ERROR,"readback");
        FILE *out=fopen(argv[i+1],"wb");require(out!=NULL,"output");
        require(fwrite(pixels,sizeof(float),W*H*4,out)==W*H*4&&fclose(out)==0,"write");
        glDeleteTextures(1,&source);require(!glIsTexture(source),"retirement");
        fprintf(stderr,"BLUR_COMPLETE %d %u\n",(i+1)/2,count);
    }
    glBindFramebuffer(GL_FRAMEBUFFER,0);glBindVertexArray(0);glUseProgram(0);
    glDeleteFramebuffers(2,fbo);glDeleteTextures(2,temp);glDeleteVertexArrays(1,&vao);glDeleteProgram(prog);
    require(glGetError()==GL_NO_ERROR&&!glIsTexture(temp[0])&&!glIsTexture(temp[1]),"cleanup");
    require(eglMakeCurrent(d,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT)&&eglDestroySurface(d,surf)&&eglDestroyContext(d,ctx)&&eglTerminate(d),"EGL cleanup");
    return 0;
}
