/* Two real client connections on one display; one bounded Rust worker.
 * Actual descriptors inherited once in fixed standard fd slots. No public
 * IPC, generic descriptor passing, renderer, or production server. */
#ifndef SUPRA_MULTI_SERVER_H
#define SUPRA_MULTI_SERVER_H
struct multi_context {
    struct lab labs[2];
    struct wl_client *clients[2];
};
static struct lab *multi_lab(struct wl_client *c,struct multi_context *ctx) {
    for(unsigned i=0;i<2;i++)if(ctx->clients[i]==c)return &ctx->labs[i];
    wl_client_post_implementation_error(c,"unknown fixture client");
    return NULL;
}
static void multi_factory(struct wl_client *c,void *data,uint32_t v,uint32_t id) {
    struct lab *lab=multi_lab(c,data);if(lab)bind_factory(c,lab,v,id);
}
static void multi_compositor(struct wl_client *c,void *data,uint32_t v,uint32_t id) {
    struct lab *lab=multi_lab(c,data);if(lab)bind_compositor(c,lab,v,id);
}
static void multi_xdg(struct wl_client *c,void *data,uint32_t v,uint32_t id) {
    struct lab *lab=multi_lab(c,data);if(lab)bind_xdg(c,lab,v,id);
}
static bool multi_exchange(int fd,unsigned char command) {
    unsigned char response=0;ssize_t n;
    do{n=send(fd,&command,1,MSG_NOSIGNAL);}while(n<0&&errno==EINTR);
    if(n!=1)return false;
    do{n=recv(fd,&response,1,0);}while(n<0&&errno==EINTR);
    return n==1&&response==command;
}
static bool multi_start(struct multi_context *ctx,int *control,pid_t *worker) {
    int pair[2];
    if(socketpair(AF_UNIX,SOCK_STREAM|SOCK_CLOEXEC,0,pair)<0)return false;
    struct timeval timeout={.tv_sec=3};
    if(setsockopt(pair[0],SOL_SOCKET,SO_RCVTIMEO,&timeout,sizeof timeout)<0||
       setsockopt(pair[0],SOL_SOCKET,SO_SNDTIMEO,&timeout,sizeof timeout)<0) {
        close(pair[0]);close(pair[1]);return false;
    }
    char args[8][32];
    for(unsigned i=0;i<2;i++){
        struct lab *l=&ctx->labs[i];
        snprintf(args[i*4],32,"%u",wl_resource_get_id(l->surface));
        snprintf(args[i*4+1],32,"%u",wl_resource_get_id(l->buffer));
        snprintf(args[i*4+2],32,"%u",l->serial);
        snprintf(args[i*4+3],32,"%zu",l->size);
    }
    fflush(stdout);
    pid_t pid=fork();
    if(pid==0) {
        close(pair[0]);
        if(dup2(ctx->labs[0].retained,STDIN_FILENO)<0||
           dup2(ctx->labs[1].retained,STDOUT_FILENO)<0||
           dup2(pair[1],STDERR_FILENO)<0)_exit(125);
        close(pair[1]);
        execl("/supra-lab","supra-lab","--dmabuf-multi",
              args[0],args[1],args[2],args[3],args[4],args[5],args[6],args[7],(char*)NULL);
        _exit(126);
    }
    close(pair[1]);
    if(pid<0){close(pair[0]);return false;}
    *control=pair[0];*worker=pid;
    return true;
}
static bool reap_multi(pid_t *pid) {
    int status=0;
    for(unsigned i=0;i<100;i++){
        pid_t result=waitpid(*pid,&status,WNOHANG);
        if(result==*pid){*pid=0;return WIFEXITED(status)&&WEXITSTATUS(status)==0;}
        if(result<0&&errno!=EINTR)return false;
        usleep(10000);
    }
    return false;
}
static const char *multi_trace[2]={"/multi-a.trace","/multi-b.trace"};
static bool replay_multi_trace(unsigned i) {
    FILE *in=fopen(multi_trace[i],"r");
    if(!in)return false;
    char *line=NULL;size_t capacity=0;ssize_t n;bool ok=true;
    printf("SUPRA_MULTI_TRACE_BEGIN=%c\n",'A'+(int)i);
    while((n=getline(&line,&capacity,in))>=0){
        if(!n||line[n-1]!='\n'||fwrite(line,1,(size_t)n,stdout)!=(size_t)n){ok=false;break;}
    }
    if(ferror(in))ok=false;
    free(line);if(fclose(in)!=0)ok=false;
    printf("SUPRA_MULTI_TRACE_END=%c\n",'A'+(int)i);
    if(unlink(multi_trace[i])<0)ok=false;
    return ok;
}
static bool run_multi(const char *node) {
    printf("SUPRA_MULTI_BEGIN\n");fflush(stdout);
    struct multi_context ctx={.labs={{.mode=MULTI_A,.drm=-1,.retained=-1,.control=-1},
                                     {.mode=MULTI_B,.drm=-1,.retained=-1,.control=-1}}};
    int pairs[2][2]={{-1,-1},{-1,-1}},control=-1;
    pid_t children[2]={0,0},worker=0;
    struct wl_display *display=NULL;
    bool ok=false,done[2]={false,false};
    unsigned phase=0;
    for(unsigned i=0;i<2;i++)if(socketpair(AF_UNIX,SOCK_STREAM|SOCK_CLOEXEC,0,pairs[i])<0)goto out;
    for(unsigned i=0;i<2;i++){
        pid_t p=fork();
        if(p==0){
            int trace=open(multi_trace[i],O_WRONLY|O_CREAT|O_EXCL|O_CLOEXEC,0600);
            if(trace<0||dup2(trace,STDERR_FILENO)<0)_exit(124);
            close(trace);
            for(unsigned j=0;j<2;j++){close(pairs[j][0]);if(j!=i&&pairs[j][1]>=0)close(pairs[j][1]);}
            int rc=client_run(pairs[i][1],node,ctx.labs[i].mode);
            fflush(NULL);_exit(rc);
        }
        if(p<0)goto out;
        children[i]=p;close(pairs[i][1]);pairs[i][1]=-1;
    }
    display=wl_display_create();
    if(!display||!wl_global_create(display,&zwp_linux_dmabuf_v1_interface,3,&ctx,multi_factory)||
       !wl_global_create(display,&wl_compositor_interface,1,&ctx,multi_compositor)||
       !wl_global_create(display,&xdg_wm_base_interface,1,&ctx,multi_xdg))goto out;
    for(unsigned i=0;i<2;i++){
        struct lab *l=&ctx.labs[i];
        l->drm=open(node,O_RDWR|O_CLOEXEC);
        if(l->drm<0)goto out;
        ctx.clients[i]=wl_client_create(display,pairs[i][0]);
        if(!ctx.clients[i])goto out;
        pairs[i][0]=-1;
        l->disconnect.notify=disconnected;
        wl_client_add_destroy_listener(ctx.clients[i],&l->disconnect);
    }
    struct timespec start,now;
    if(clock_gettime(CLOCK_MONOTONIC,&start)<0)goto out;
    for(;;){
        if(wl_event_loop_dispatch(wl_display_get_event_loop(display),20)<0&&errno!=EINTR)goto out;
        struct lab *a=&ctx.labs[0],*b=&ctx.labs[1];
        for(unsigned i=0;i<2;i++)if(!done[i]){
            int status;pid_t r=waitpid(children[i],&status,WNOHANG);
            if(r==children[i]){children[i]=0;done[i]=true;if(!WIFEXITED(status)||WEXITSTATUS(status)!=0)goto out;}
            else if(r<0&&errno!=EINTR)goto out;
        }
        if(phase==0&&a->commits==1&&b->commits==1){
            if(a->gone||b->gone||!a->buffer||!b->buffer||!a->surface||!b->surface)goto out;
            if(wl_resource_get_id(a->surface)!=wl_resource_get_id(b->surface)||
               wl_resource_get_id(a->buffer)!=wl_resource_get_id(b->buffer)||a->serial==b->serial)goto out;
            printf("SUPRA_MULTI_BOTH_COMMITTED\n");
            if(!multi_start(&ctx,&control,&worker)||!multi_exchange(control,1))goto out;
            wl_buffer_send_release(a->buffer);++a->releases;
            printf("SUPRA_MULTI_WIRE_RELEASE_A\n");phase=1;
        }
        if(phase==1&&a->gone&&done[0]){
            if(b->gone||done[1]||!b->buffer||!b->surface||a->buffer||a->surface||a->destroyed!=1)goto out;
            printf("SUPRA_MULTI_A_GONE\n");
            if(!multi_exchange(control,2))goto out;
            wl_buffer_send_release(b->buffer);++b->releases;
            printf("SUPRA_MULTI_WIRE_RELEASE_B\n");phase=2;
        }
        if(phase==2&&b->gone&&done[1]){
            if(b->buffer||b->surface||b->destroyed!=1)goto out;
            printf("SUPRA_MULTI_B_GONE\n");
            if(!multi_exchange(control,3))goto out;
            close(control);control=-1;
            if(!reap_multi(&worker))goto out;
            for(unsigned i=0;i<2;i++){
                struct lab *l=&ctx.labs[i];
                if(l->params_created!=1||l->params_destroyed!=1||l->created!=1||
                   l->destroyed!=1||l->surface_destroyed!=1||l->rejected||l->top||l->xdg||
                   l->attached!=1||l->commits!=1||l->releases!=1||!verify_bytes(l,"RETAINED_BYTES"))goto out;
            }
            ok=replay_multi_trace(0)&&replay_multi_trace(1);break;
        }
        wl_display_flush_clients(display);
        if(clock_gettime(CLOCK_MONOTONIC,&now)<0||now.tv_sec-start.tv_sec>10)goto out;
    }
out:
    if(control>=0)close(control);
    if(worker>0){kill(worker,SIGKILL);while(waitpid(worker,NULL,0)<0&&errno==EINTR){}}
    for(unsigned i=0;i<2;i++)if(children[i]>0){kill(children[i],SIGKILL);while(waitpid(children[i],NULL,0)<0&&errno==EINTR){}}
    if(display){wl_display_destroy_clients(display);wl_display_destroy(display);}
    for(unsigned i=0;i<2;i++){
        for(unsigned j=0;j<2;j++)if(pairs[i][j]>=0)close(pairs[i][j]);
        if(ctx.labs[i].retained>=0)close(ctx.labs[i].retained);
        if(ctx.labs[i].drm>=0)close(ctx.labs[i].drm);
    }
    if(!ok){for(unsigned i=0;i<2;i++)unlink(multi_trace[i]);}
    printf("SUPRA_MULTI_END=%s\n",ok?"PASS":"FAIL");
    return ok;
}
#endif
