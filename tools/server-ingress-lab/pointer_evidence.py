"""Check actual client-side wl_pointer wire traces, not the Rust event log."""
import re
from evidence import EVENT
from lifecycle_evidence import ref

def events(trace):
    surface=pointer=None
    result=[]
    serials=[]
    for line in trace.splitlines():
        match=EVENT.search(line)
        if not match: continue
        interface,oid,event,args=match.groups()
        request="->" in line[:match.start()]
        if request and interface=="wl_compositor" and event=="create_surface":
            surface=ref(args,"wl_surface")
        if request and interface=="wl_seat" and event=="get_pointer":
            pointer=ref(args,"wl_pointer")
        if interface!="wl_pointer" or request: continue
        if oid!=pointer: raise ValueError("Wrong pointer object")
        fields=[x.strip() for x in args.split(",")]
        if event in ("enter","leave","button"):
            serials.append(int(fields[0]))
        if event in ("enter","leave") and ref(fields[1],"wl_surface")!=surface:
            raise ValueError("Wrong pointer surface")
        if event=="enter": result.append((event,float(fields[2]),float(fields[3])))
        elif event=="leave": result.append((event,))
        elif event=="motion": result.append((event,float(fields[1]),float(fields[2])))
        elif event=="button": result.append((event,int(fields[2]),int(fields[3])))
        else: raise ValueError("Unexpected pointer event")
    if pointer is None or serials!=sorted(set(serials)): raise ValueError("Missing pointer or bad serials")
    return result,serials

def verify(a,b):
    first,sa=events(a)
    second,sb=events(b)
    if first!=[("enter",57.,20.),("button",272,1),("motion",172.,50.),("button",272,0),
               ("leave",),("enter",27.,10.),("button",272,1)]:
        raise ValueError(f"Wrong first-client grab: {first}")
    if second!=[("enter",118.,31.),("leave",),("enter",118.,31.),("leave",)]:
        raise ValueError(f"Wrong survivor pointer events: {second}")
    if set(sa)&set(sb): raise ValueError("Repeated global serial")
    return {"wayland_pointer_wire_verified":True,"implicit_grab_release_owner_verified":True,
            "dead_grab_release_suppressed_verified":True,"pointer_surface_local_verified":True,
            "pointer_wire_events":len(first)+len(second),"physical_input_verified":False,
            "wayland_keyboard_wire_verified":False}
