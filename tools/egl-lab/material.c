/* Private material shader using existing SupraGlass geometry and filtered backdrop. */
#include <EGL/egl.h>
#include <GLES3/gl3.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>

enum {W=96,H=32,PARAMS=13};
#ifdef SUPRA_INTEGRATED_BLUR
#include "gaussian_shader.h"
enum {MAX_TAPS=73};
#endif
static void require(int ok,const char *reason){
    if(!ok){fprintf(stderr,"MATERIAL_FAIL %s EGL=%x GL=%x\n",reason,eglGetError(),glGetError());exit(1);}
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
    "uniform sampler2D original;uniform sampler2D backdrop;uniform sampler2D geometry;"
    "uniform vec4 profile;uniform vec3 indices,tint,reflection;"
    "layout(location=0) out vec4 pixel;"
    "vec3 bilinear(vec2 p){vec2 q=clamp(p,vec2(0),vec2(textureSize(backdrop,0)-ivec2(1)));"
    "ivec2 a=ivec2(floor(q));ivec2 b=min(a+ivec2(1),textureSize(backdrop,0)-ivec2(1));vec2 t=fract(q);"
    "return mix(mix(texelFetch(backdrop,a,0).rgb,texelFetch(backdrop,ivec2(b.x,a.y),0).rgb,t.x),"
    "mix(texelFetch(backdrop,ivec2(a.x,b.y),0).rgb,texelFetch(backdrop,b,0).rgb,t.x),t.y);}"
    "void main(){ivec2 p=ivec2(gl_FragCoord.xy);vec4 g=texelFetch(geometry,p,0);vec3 orig=texelFetch(original,p,0).rgb;"
    "if(g.w==0.0){pixel=vec4(orig,1.0);return;}"
    "float u=-g.x/profile.x;float slope=(u>0.0&&u<1.0)?profile.z*4.0*u*(1.0-u):0.0;"
    "float nz=inversesqrt(1.0+slope*slope);vec3 rgb;"
    "for(int c=0;c<3;c++){float index=indices[c];float eta=1.0/index;"
    "float ct=sqrt(max(0.0,1.0-eta*eta*(1.0-nz*nz)));float co=eta*nz-ct;"
    "float tz=-eta+co*nz;float shift=index==1.0?0.0:profile.y*co*slope*nz/(-tz);"
    "float fresnel=0.0;if(index!=1.0){float rs=(nz-index*ct)/(nz+index*ct);float rp=(index*nz-ct)/(index*nz+ct);fresnel=clamp(0.5*(rs*rs+rp*rp),0.0,1.0);}"
    "float transmission=mix(bilinear(vec2(p)+shift*normalize(g.yz))[c],tint[c],profile.w);"
    "rgb[c]=mix(orig[c],mix(transmission,reflection[c],fresnel),g.w);}"
    "pixel=vec4(clamp(rgb,0.0,1.0),1.0);}";
int main(int argc,char **argv){
    int session=argc==3&&!strcmp(argv[1],"--session");
#ifndef SUPRA_INTEGRATED_BLUR
    require(!session,"session requires integrated blur");
#endif
    require(session||(argc>=3&&argc<=17&&argc%2==1),"input/output pairs");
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
    fprintf(stderr,"MATERIAL_RENDERER %s\n",renderer);
    const char *ext=(const char*)glGetString(GL_EXTENSIONS);
    require(ext&&strstr(ext,"GL_EXT_color_buffer_float"),"FP32 color attachment");
    GLuint v=shader(GL_VERTEX_SHADER,vs),s=shader(GL_FRAGMENT_SHADER,fs),prog=glCreateProgram();
    glAttachShader(prog,v);glAttachShader(prog,s);glLinkProgram(prog);
    GLint linked=0;glGetProgramiv(prog,GL_LINK_STATUS,&linked);require(linked,"link");
    glDeleteShader(v);glDeleteShader(s);glUseProgram(prog);
    glUniform1i(glGetUniformLocation(prog,"original"),0);
    glUniform1i(glGetUniformLocation(prog,"backdrop"),1);
    glUniform1i(glGetUniformLocation(prog,"geometry"),2);
    GLuint vao;glGenVertexArrays(1,&vao);glBindVertexArray(vao);
    glDisable(GL_BLEND);glDisable(GL_DITHER);glViewport(0,0,W,H);
    GLuint temp=texture(NULL),fbo;glGenFramebuffers(1,&fbo);
    glBindFramebuffer(GL_FRAMEBUFFER,fbo);glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,temp,0);
    require(glCheckFramebufferStatus(GL_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE,"FP32 framebuffer");
#ifdef SUPRA_INTEGRATED_BLUR
    GLuint bv=shader(GL_VERTEX_SHADER,vs),bs=shader(GL_FRAGMENT_SHADER,gaussian_fs),bp=glCreateProgram();
    glAttachShader(bp,bv);glAttachShader(bp,bs);glLinkProgram(bp);
    glGetProgramiv(bp,GL_LINK_STATUS,&linked);require(linked,"blur link");
    glDeleteShader(bv);glDeleteShader(bs);
    GLuint bt[2]={texture(NULL),texture(NULL)},bf[2];glGenFramebuffers(2,bf);
    for(int k=0;k<2;k++){
        glBindFramebuffer(GL_FRAMEBUFFER,bf[k]);
        glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,bt[k],0);
        require(glCheckFramebufferStatus(GL_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE,"blur framebuffer");
    }
#endif
    unsigned completed=0;
    if(session){puts("READY");require(fflush(stdout)==0,"ready");}
    for(int i=1;session||i<argc;i+=2){
        char input_path[4096],output_path[4096],line[64],wanted[64];
        const char *input_name,*output_name;
        if(session){
            require(fgets(line,sizeof line,stdin)!=NULL,"session command");
            if(!strcmp(line,"STOP\n")){require(completed==8,"incomplete session");break;}
            require(completed<8,"frame bound");
            int length=snprintf(wanted,sizeof wanted,"FRAME %u\n",completed+1);
            require(length>0&&(size_t)length<sizeof wanted&&!strcmp(line,wanted),"frame sequence");
            int a=snprintf(input_path,sizeof input_path,"%s/live-optical-%u.pipeline.bin",argv[2],completed+1);
            int b=snprintf(output_path,sizeof output_path,"%s/live-optical-%u.f32",argv[2],completed+1);
            require(a>0&&(size_t)a<sizeof input_path&&b>0&&(size_t)b<sizeof output_path,"path extent");
            input_name=input_path;output_name=output_path;
        }else{input_name=argv[i];output_name=argv[i+1];}
        FILE *in=fopen(input_name,"rb");require(in!=NULL,"input");
        float params[PARAMS],pixels[W*H*4];GLuint sources[3];
#ifdef SUPRA_INTEGRATED_BLUR
        uint32_t count;float weights[MAX_TAPS],sum=0.0f;
        require(fread(&count,sizeof count,1,in)==1&&count>0&&count<=MAX_TAPS&&count%2==1,"tap count");
        require(fread(weights,sizeof(float),count,in)==count,"weights");
        for(unsigned j=0;j<count;j++){require(isfinite(weights[j])&&weights[j]>=0.0f&&weights[j]<=1.0f,"weight");sum+=weights[j];}
        require(fabsf(sum-1.0f)<0.00001f,"normalized kernel");
#endif
        require(fread(params,sizeof(float),PARAMS,in)==PARAMS,"parameters");
        for(int c=0;c<PARAMS;c++)require(isfinite(params[c]),"finite params");
        for(int t=0;t<3;t++){
#ifdef SUPRA_INTEGRATED_BLUR
            if(t==1){sources[t]=0;continue;} /* No CPU-filtered input in this format. */
#endif
            require(fread(pixels,sizeof(float),W*H*4,in)==W*H*4,"texture extent");
            glActiveTexture(GL_TEXTURE0+t);sources[t]=texture(pixels);
        }
        require(fgetc(in)==EOF&&!ferror(in)&&fclose(in)==0,"trailing bytes");
#ifdef SUPRA_INTEGRATED_BLUR
        glUseProgram(bp);glUniform1i(glGetUniformLocation(bp,"source"),0);
        glUniform1i(glGetUniformLocation(bp,"radius"),(GLint)(count/2));
        glUniform1fv(glGetUniformLocation(bp,"weights[0]"),(GLsizei)count,weights);
        glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,sources[0]);
        glBindFramebuffer(GL_FRAMEBUFFER,bf[0]);glUniform2i(glGetUniformLocation(bp,"direction"),1,0);
        glDrawArrays(GL_TRIANGLES,0,3);require(glGetError()==GL_NO_ERROR,"horizontal");
        glBindTexture(GL_TEXTURE_2D,bt[0]);glBindFramebuffer(GL_FRAMEBUFFER,bf[1]);
        glUniform2i(glGetUniformLocation(bp,"direction"),0,1);
        glDrawArrays(GL_TRIANGLES,0,3);require(glGetError()==GL_NO_ERROR,"vertical");
        glBindFramebuffer(GL_FRAMEBUFFER,fbo);glUseProgram(prog);
        glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,sources[0]);
        glActiveTexture(GL_TEXTURE1);glBindTexture(GL_TEXTURE_2D,bt[1]);
        glActiveTexture(GL_TEXTURE2);glBindTexture(GL_TEXTURE_2D,sources[2]);
        fprintf(stderr,"PIPELINE_BLUR %u %u\n",completed+1,count);
#endif
        glUniform4fv(glGetUniformLocation(prog,"profile"),1,params);
        glUniform3fv(glGetUniformLocation(prog,"indices"),1,params+4);
        glUniform3fv(glGetUniformLocation(prog,"tint"),1,params+7);
        glUniform3fv(glGetUniformLocation(prog,"reflection"),1,params+10);
        glDrawArrays(GL_TRIANGLES,0,3);require(glGetError()==GL_NO_ERROR,"draw");
        GLsync fence=glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE,0);require(fence!=NULL,"fence");
        GLenum wait=glClientWaitSync(fence,GL_SYNC_FLUSH_COMMANDS_BIT,5000000000ull);
        require(wait==GL_ALREADY_SIGNALED||wait==GL_CONDITION_SATISFIED,"fence wait");glDeleteSync(fence);
        glReadPixels(0,0,W,H,GL_RGBA,GL_FLOAT,pixels);require(glGetError()==GL_NO_ERROR,"readback");
        FILE *out=fopen(output_name,"wb");require(out!=NULL,"output");
        require(fwrite(pixels,sizeof(float),W*H*4,out)==W*H*4&&fclose(out)==0,"write");
        glDeleteTextures(3,sources);
        for(int t=0;t<3;t++)require(!glIsTexture(sources[t]),"source retirement");
        completed++;
        fprintf(stderr,"MATERIAL_COMPLETE %u\n",completed);
        require(fflush(stderr)==0,"frame log");
        if(session){printf("DONE %u\n",completed);require(fflush(stdout)==0,"frame reply");}
    }
    glBindFramebuffer(GL_FRAMEBUFFER,0);glBindVertexArray(0);glUseProgram(0);
#ifdef SUPRA_INTEGRATED_BLUR
    glDeleteFramebuffers(2,bf);glDeleteTextures(2,bt);glDeleteProgram(bp);
    require(!glIsTexture(bt[0])&&!glIsTexture(bt[1])&&!glIsProgram(bp),"blur cleanup");
#endif
    glDeleteFramebuffers(1,&fbo);glDeleteTextures(1,&temp);glDeleteVertexArrays(1,&vao);glDeleteProgram(prog);
    require(glGetError()==GL_NO_ERROR&&!glIsTexture(temp),"cleanup");
    require(eglMakeCurrent(d,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT)&&eglDestroySurface(d,surf)&&eglDestroyContext(d,ctx)&&eglTerminate(d),"EGL cleanup");
    if(session){
        fprintf(stderr,"MATERIAL_SESSION_CLEAN %u\n",completed);
        require(fflush(stderr)==0,"cleanup log");
        puts("CLEAN");require(fflush(stdout)==0,"cleanup reply");
    }
    return 0;
}
