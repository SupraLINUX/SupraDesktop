/* Private two-layer fixture: the existing canonical coordinator supplies
 * actual active leases in stacking order, not arbitrary client FDs.
 * Uses the same EGL context setup and bounded linear import as dmabuf.c. */
#ifndef SUPRA_EGL_DMABUF_SCENE_H
#define SUPRA_EGL_DMABUF_SCENE_H
enum {SCENE_W=96};
static GLuint scene_texture(EGLDisplay display,PFNEGLCREATEIMAGEKHRPROC create,
        PFNEGLDESTROYIMAGEKHRPROC destroy,PFNGLEGLIMAGETARGETTEXTURE2DOESPROC target,
        int fd,GLenum unit){
    require(lseek(fd,0,SEEK_END)==W*H*4&&lseek(fd,0,SEEK_SET)==0,"scene exact extent");
    EGLint attrs[]={EGL_WIDTH,W,EGL_HEIGHT,H,EGL_LINUX_DRM_FOURCC_EXT,DRM_FORMAT_XRGB8888,
        EGL_DMA_BUF_PLANE0_FD_EXT,fd,EGL_DMA_BUF_PLANE0_OFFSET_EXT,0,EGL_DMA_BUF_PLANE0_PITCH_EXT,W*4,EGL_NONE};
    EGLImageKHR image=create(display,EGL_NO_CONTEXT,EGL_LINUX_DMA_BUF_EXT,NULL,attrs);
    require(image!=EGL_NO_IMAGE_KHR,"scene image import");
    require(close(fd)==0,"scene close inherited duplicate");
    GLuint texture;glGenTextures(1,&texture);glActiveTexture(unit);glBindTexture(GL_TEXTURE_2D,texture);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_NEAREST);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_NEAREST);
    target(GL_TEXTURE_2D,image);require(glGetError()==GL_NO_ERROR&&destroy(display,image),"scene image sibling");
    return texture;
}
static void compose_scene(EGLDisplay display,PFNEGLCREATEIMAGEKHRPROC create,
        PFNEGLDESTROYIMAGEKHRPROC destroy,PFNGLEGLIMAGETARGETTEXTURE2DOESPROC target,int both){
    const char *mode=both?"both":"only-b";
    fprintf(evidence,"SUPRA_EGL_SCENE_BEGIN=%s\n",mode);
    GLuint a=both?scene_texture(display,create,destroy,target,STDIN_FILENO,GL_TEXTURE0):0;
    GLuint b=scene_texture(display,create,destroy,target,both?STDOUT_FILENO:STDIN_FILENO,GL_TEXTURE1);
    require(!both||a!=b,"distinct scene textures");
    const char *vs="#version 300 es\nvoid main(){vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));gl_Position=vec4(p*2.0-1.0,0,1);}";
    const char *fs="#version 300 es\nprecision highp float;uniform sampler2D lower,upper;uniform int has_lower;out vec4 pixel;"
        "void main(){ivec2 p=ivec2(gl_FragCoord.xy);if(p.x>=32)pixel=texelFetch(upper,p-ivec2(32,0),0);"
        "else if(has_lower!=0)pixel=texelFetch(lower,p,0);else pixel=vec4(0,0,0,1);}";
    GLuint v=shader(GL_VERTEX_SHADER,vs),s=shader(GL_FRAGMENT_SHADER,fs),prog=glCreateProgram();
    glAttachShader(prog,v);glAttachShader(prog,s);glLinkProgram(prog);GLint linked=0;glGetProgramiv(prog,GL_LINK_STATUS,&linked);require(linked,"scene program");
    glDeleteShader(v);glDeleteShader(s);glUseProgram(prog);
    glUniform1i(glGetUniformLocation(prog,"lower"),0);glUniform1i(glGetUniformLocation(prog,"upper"),1);
    glUniform1i(glGetUniformLocation(prog,"has_lower"),both);
    GLuint vao;glGenVertexArrays(1,&vao);glBindVertexArray(vao);
    glViewport(0,0,SCENE_W,H);glDisable(GL_DITHER);glDisable(GL_BLEND);
    glDrawArrays(GL_TRIANGLES,0,3);require(glGetError()==GL_NO_ERROR,"scene draw");
    GLsync fence=glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE,0);require(fence!=NULL,"scene fence");
    GLenum waited=glClientWaitSync(fence,GL_SYNC_FLUSH_COMMANDS_BIT,5000000000ull);
    require(waited==GL_ALREADY_SIGNALED||waited==GL_CONDITION_SATISFIED,"scene fence completion");glDeleteSync(fence);
    unsigned char pixels[SCENE_W*H*4];glReadPixels(0,0,SCENE_W,H,GL_RGBA,GL_UNSIGNED_BYTE,pixels);
    require(glGetError()==GL_NO_ERROR,"scene readback");
    /* One serial record; no output is sent to a buffer descriptor. */
    char line[sizeof pixels*2+64];
    int n=snprintf(line,sizeof line,"SUPRA_EGL_SCENE_PIXELS=%s:",mode);
    require(n>0&&(size_t)n+sizeof pixels*2+2<=sizeof line,"scene record");
    const char hex[]="0123456789abcdef";
    for(size_t i=0;i<sizeof pixels;i++){line[n++]=hex[pixels[i]>>4];line[n++]=hex[pixels[i]&15];}
    line[n++]='\n';line[n]='\0';require(fputs(line,evidence)>=0&&fflush(evidence)==0,"scene serial");
    glActiveTexture(GL_TEXTURE1);glBindTexture(GL_TEXTURE_2D,0);glDeleteTextures(1,&b);
    glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,0);if(both)glDeleteTextures(1,&a);
    require(!glIsTexture(b)&&(!both||!glIsTexture(a)),"scene retirement");
    glBindVertexArray(0);glDeleteVertexArrays(1,&vao);glUseProgram(0);glDeleteProgram(prog);
    require(glGetError()==GL_NO_ERROR,"scene cleanup");
}
#endif
