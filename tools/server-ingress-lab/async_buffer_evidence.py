"""Wire event and worker-disposition checks independent of Rust scheduling."""
def verify(events,worker,log):
    wanted=[
        ("attach",1,1),("done",1,1),
        ("attach",2,1),("done",2,1),
        ("attach",1,2),("release",2,1),("release",1,2),("done",1,2),
        ("destroy",1,1),("destroy",1,2),
        ("attach",3,1),("done",3,1),
        ("attach",2,2),("done",2,2)]
    if events!=wanted:raise ValueError(f"wrong async wire chronology: {events}")
    if worker!=["RELEASE_2_1","RELEASE_1_2","DESTROY_DEFERRED_1_1","RETIRE_1_1",
                "DISCONNECT_DEFERRED_2","RETIRE_2_2","RETIRE_3_1"]:
        raise ValueError("wrong consumer disposition sequence")
    if not (log.index("SUPRA_ASYNC_DESTROY_DEFERRED_1_1")<
            log.index("SUPRA_SURFACES_DESTROY_1_SURVIVOR_EXACT")<
            log.index("SUPRA_ASYNC_RETIRE_1_1")<
            log.index("SUPRA_SURFACES_FRAME_3_1")):
        raise ValueError("old lease did not survive surface retirement")
    return {"real_wayland_async_release_verified":True,
            "callback_before_release_verified":True,"deferred_destroy_verified":True,
            "disconnect_two_active_consumers_verified":True,
            "wire_release_events":2,"wire_frame_callbacks":5,
            "consumer_retirements_without_release":3,
            "copied_shm_consumer_verified":True,
            "survivor_frame_retained_verified":False,
            "renderer_recomposition_verified":False,
            "client_mapping_retained_verified":False,
            "gpu_fence_verified":False}
