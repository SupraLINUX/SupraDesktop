/* One controlled persistent canonical worker, two commits. The actual
 * descriptor is inherited once; the bidirectional socket carries only
 * a one-byte round request/ack. Never expose this to arbitrary clients. */
#ifndef SUPRA_PERSISTENT_SERVER_H
#define SUPRA_PERSISTENT_SERVER_H
static bool persistent_start(struct lab *lab) {
    int pair[2];
    if(socketpair(AF_UNIX,SOCK_STREAM|SOCK_CLOEXEC,0,pair)<0)return false;
    struct timeval timeout={.tv_sec=3};
    if(setsockopt(pair[0],SOL_SOCKET,SO_RCVTIMEO,&timeout,sizeof timeout)<0||
       setsockopt(pair[0],SOL_SOCKET,SO_SNDTIMEO,&timeout,sizeof timeout)<0) {
        close(pair[0]);close(pair[1]);return false;
    }
    char surface[16],buffer[16],serial[16],size[32];
    snprintf(surface,sizeof surface,"%u",wl_resource_get_id(lab->surface));
    snprintf(buffer,sizeof buffer,"%u",wl_resource_get_id(lab->buffer));
    snprintf(serial,sizeof serial,"%u",lab->serial);
    snprintf(size,sizeof size,"%zu",lab->size);
    fflush(stdout);
    pid_t pid=fork();
    if(pid==0) {
        close(pair[0]);
        if(dup2(lab->retained,STDIN_FILENO)<0||dup2(pair[1],STDOUT_FILENO)<0)_exit(125);
        close(pair[1]);
        execl("/supra-lab","supra-lab","--dmabuf-lease",surface,buffer,serial,size,"xdg-persistent",(char*)NULL);
        _exit(126);
    }
    close(pair[1]);
    if(pid<0){close(pair[0]);return false;}
    lab->worker=pid;lab->control=pair[0];
    return true;
}
static bool persistent_commit(struct lab *lab) {
    if(lab->commits==1) {
        if(lab->worker||lab->control>=0||!persistent_start(lab))return false;
    } else if(lab->commits!=2||lab->worker<=0||lab->control<0)return false;
    unsigned char round=(unsigned char)lab->commits,response=0;
    ssize_t n;
    do {n=send(lab->control,&round,1,MSG_NOSIGNAL);} while(n<0&&errno==EINTR);
    if(n!=1)return false;
    do {n=recv(lab->control,&response,1,0);} while(n<0&&errno==EINTR);
    if(n!=1||response!=round)return false;
    if(round==2) {
        close(lab->control);lab->control=-1;
        // Worker returns immediately after successful second response.
        // Bound the reap as well, so teardown cannot hang the fixture.
        int status=0;
        for(unsigned i=0;i<100;++i) {
            pid_t result=waitpid(lab->worker,&status,WNOHANG);
            if(result==lab->worker){lab->worker=0;return WIFEXITED(status)&&WEXITSTATUS(status)==0;}
            if(result<0&&errno!=EINTR)return false;
            usleep(10000);
        }
        return false;
    }
    return true;
}
#endif
