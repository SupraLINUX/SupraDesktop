/* Private same-context optical candidate; shared shader math. */
#include <math.h>
#include "gaussian_shader.h"
#include "material_shader.h"

enum {FUSED_TAPS=73,FUSED_PARAMS=13};
typedef struct {
    GLuint linear,blur,material,tex[4],fbo[4],geometry;
} FusedOptics;

static GLuint fused_program(const char *fragment){
    GLuint v=shader(GL_VERTEX_SHADER,vs),s=shader(GL_FRAGMENT_SHADER,fragment),p=glCreateProgram();
    glAttachShader(p,v);glAttachShader(p,s);glLinkProgram(p);
    GLint ok=0;glGetProgramiv(p,GL_LINK_STATUS,&ok);check(ok,"optical program");
    glDeleteShader(v);glDeleteShader(s);return p;
}
static GLuint fused_texture(void){
    GLuint t;glGenTextures(1,&t);glBindTexture(GL_TEXTURE_2D,t);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_NEAREST);
    glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA32F,W,H,0,GL_RGBA,GL_FLOAT,NULL);
    check(glGetError()==GL_NO_ERROR,"optical texture");return t;
}
static void fused_init(FusedOptics *o){
    const char *ext=(const char*)glGetString(GL_EXTENSIONS);
    check(ext&&strstr(ext,"GL_EXT_color_buffer_float"),"float color attachment");
    const char *decode="#version 300 es\nprecision highp float;precision highp usampler2D;"
        "uniform usampler2D source;out vec4 pixel;"
        "void main(){vec3 c=vec3(texelFetch(source,ivec2(gl_FragCoord.xy),0).rgb)/255.0;"
        "pixel=vec4(mix(pow((c+0.055)/1.055,vec3(2.4)),c/12.92,lessThanEqual(c,vec3(0.04045))),1.0);}";
    o->linear=fused_program(decode);o->blur=fused_program(gaussian_fs);o->material=fused_program(material_fs);
    glGenFramebuffers(4,o->fbo);
    for(int k=0;k<4;k++){
        o->tex[k]=fused_texture();glBindFramebuffer(GL_FRAMEBUFFER,o->fbo[k]);
        glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,o->tex[k],0);
        check(glCheckFramebufferStatus(GL_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE,"optical framebuffer");
    }
    o->geometry=fused_texture();
    glUseProgram(o->linear);glUniform1i(glGetUniformLocation(o->linear,"source"),0);
    glUseProgram(o->blur);glUniform1i(glGetUniformLocation(o->blur,"source"),0);
    glUseProgram(o->material);glUniform1i(glGetUniformLocation(o->material,"original"),0);
    glUniform1i(glGetUniformLocation(o->material,"backdrop"),1);
    glUniform1i(glGetUniformLocation(o->material,"geometry"),2);
    fprintf(stderr,"FUSED_OPTICAL_INIT 4 3\n");
}
static void fused_bind(GLenum unit,GLuint tex){
    glActiveTexture(unit);glBindTexture(GL_TEXTURE_2D,tex);
}
static void fused_draw(FusedOptics *o,GLuint source,const char *directory,unsigned frame){
    check(frame>=1&&frame<=8,"optical frame bound");
    const char *profiles=getenv("SUPRA_LAB_FUSED_PROFILE_DIR");
    check(profiles!=NULL,"optical profile directory");
    char name[4096];int n=snprintf(name,sizeof name,"%s/profile-%u.bin",profiles,frame);
    check(n>0&&(size_t)n<sizeof name,"profile path");
    FILE *in=fopen(name,"rb");check(in!=NULL,"optical profile");
    uint32_t count;float weights[FUSED_TAPS],params[FUSED_PARAMS],pixels[W*H*4],sum=0.0f;
    check(fread(&count,sizeof count,1,in)==1&&count==(frame==8?1u:13u),"profile taps");
    check(fread(weights,sizeof(float),count,in)==count&&fread(params,sizeof(float),FUSED_PARAMS,in)==FUSED_PARAMS&&
          fread(pixels,sizeof(float),W*H*4,in)==W*H*4&&fgetc(in)==EOF&&!ferror(in)&&fclose(in)==0,"profile extent");
    for(unsigned k=0;k<count;k++){check(isfinite(weights[k])&&weights[k]>=0&&weights[k]<=1,"weight");sum+=weights[k];}
    check(fabsf(sum-1.0f)<0.00001f,"normalized kernel");
    for(int k=0;k<FUSED_PARAMS;k++)check(isfinite(params[k]),"finite profile");
    for(int k=0;k<W*H*4;k++)check(isfinite(pixels[k]),"finite geometry");
    fused_bind(GL_TEXTURE2,o->geometry);
    glTexSubImage2D(GL_TEXTURE_2D,0,0,0,W,H,GL_RGBA,GL_FLOAT,pixels);
    /* The only scene input is the retained integer composition texture. */
    glUseProgram(o->linear);fused_bind(GL_TEXTURE0,source);
    glBindFramebuffer(GL_FRAMEBUFFER,o->fbo[0]);glDrawArrays(GL_TRIANGLES,0,3);
    check(glGetError()==GL_NO_ERROR,"linear decode");
    glUseProgram(o->blur);glUniform1i(glGetUniformLocation(o->blur,"radius"),(GLint)(count/2));
    glUniform1fv(glGetUniformLocation(o->blur,"weights[0]"),(GLsizei)count,weights);
    fused_bind(GL_TEXTURE0,o->tex[0]);glBindFramebuffer(GL_FRAMEBUFFER,o->fbo[1]);
    glUniform2i(glGetUniformLocation(o->blur,"direction"),1,0);glDrawArrays(GL_TRIANGLES,0,3);
    check(glGetError()==GL_NO_ERROR,"fused horizontal");
    fused_bind(GL_TEXTURE0,o->tex[1]);glBindFramebuffer(GL_FRAMEBUFFER,o->fbo[2]);
    glUniform2i(glGetUniformLocation(o->blur,"direction"),0,1);glDrawArrays(GL_TRIANGLES,0,3);
    check(glGetError()==GL_NO_ERROR,"fused vertical");
    glUseProgram(o->material);fused_bind(GL_TEXTURE0,o->tex[0]);fused_bind(GL_TEXTURE1,o->tex[2]);fused_bind(GL_TEXTURE2,o->geometry);
    glBindFramebuffer(GL_FRAMEBUFFER,o->fbo[3]);
    glUniform4fv(glGetUniformLocation(o->material,"profile"),1,params);
    glUniform3fv(glGetUniformLocation(o->material,"indices"),1,params+4);
    glUniform3fv(glGetUniformLocation(o->material,"tint"),1,params+7);
    glUniform3fv(glGetUniformLocation(o->material,"reflection"),1,params+10);
    glDrawArrays(GL_TRIANGLES,0,3);check(glGetError()==GL_NO_ERROR,"fused material");
    GLsync fence=glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE,0);check(fence!=NULL,"optical fence");
    GLenum wait=glClientWaitSync(fence,GL_SYNC_FLUSH_COMMANDS_BIT,5000000000ull);
    check(wait==GL_ALREADY_SIGNALED||wait==GL_CONDITION_SATISFIED,"optical fence completion");glDeleteSync(fence);
    glReadPixels(0,0,W,H,GL_RGBA,GL_FLOAT,pixels);check(glGetError()==GL_NO_ERROR,"optical readback");
    n=snprintf(name,sizeof name,"%s/live-optical-%u.f32",directory,frame);
    check(n>0&&(size_t)n<sizeof name,"optical output path");
    FILE *out=fopen(name,"wb");check(out!=NULL,"optical output");
    check(fwrite(pixels,sizeof(float),W*H*4,out)==W*H*4&&fclose(out)==0,"optical output write");
    fprintf(stderr,"FUSED_OPTICAL_COMPLETE %u %u\n",frame,count);
}
static void fused_retire(FusedOptics *o){
    glBindFramebuffer(GL_FRAMEBUFFER,0);glUseProgram(0);
    glDeleteFramebuffers(4,o->fbo);glDeleteTextures(4,o->tex);glDeleteTextures(1,&o->geometry);
    glDeleteProgram(o->linear);glDeleteProgram(o->blur);glDeleteProgram(o->material);
    for(int k=0;k<4;k++)check(!glIsFramebuffer(o->fbo[k])&&!glIsTexture(o->tex[k]),"optical targets retired");
    check(!glIsTexture(o->geometry)&&!glIsProgram(o->linear)&&!glIsProgram(o->blur)&&!glIsProgram(o->material),"optical resources retired");
    fprintf(stderr,"FUSED_OPTICAL_CLEAN 4 3\n");
}
