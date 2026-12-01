"""Actual four-client device lifecycle, in addition to the pixel oracle."""
from evidence import EVENT
from lifecycle_evidence import ref
from seat_evidence import seat_identity
from pointer_evidence import events as pointer_events
from keyboard_evidence import events as keyboard_events


def device_ids(trace):
    ids=[]
    for line in trace.splitlines():
        m=EVENT.search(line)
        if not m or "->" not in line[:m.start()]:
            continue
        iface,_,name,args=m.groups()
        if iface=="wl_seat" and name in ("get_pointer","get_keyboard"):
            ids.append(ref(args,"wl_"+name.removeprefix("get_")))
    if len(ids)!=2:
        raise ValueError("missing exact device resource IDs")
    return tuple(ids)


def verify(traces):
    if len({seat_identity(t) for t in traces.values()})!=1:
        raise ValueError("different seat globals")
    ids={device_ids(t) for t in traces.values()}
    if len(ids)!=1:
        raise ValueError("device wire IDs not reused in fixture")
    pointers={n:pointer_events(t) for n,t in traces.items()}
    keys={n:keyboard_events(t) for n,t in traces.items()}
    expected_ptr={
        1:[("enter",10.,20.),("button",272,1)],
        2:[("enter",110.,20.),("leave",)],
        3:[],
        4:[("enter",10.,20.),("button",272,1),("button",272,0),("leave",)],
    }
    expected_key={
        1:[("E",),("M",0,0,0,0),("K",42,1),("M",1,0,0,0)],
        2:[("E",42),("M",1,0,0,0),("K",42,0),("M",0,0,0,0),("L",)],
        3:[],
        4:[("E",),("M",0,0,0,0),("K",30,1),("K",30,0),("L",)],
    }
    serials=[]
    for n in (1,2,3,4):
        if pointers[n][0]!=expected_ptr[n] or keys[n][0]!=expected_key[n]:
            raise ValueError(f"unexpected input for client {n}: {pointers[n][0]}, {keys[n][0]}")
        serials.extend(pointers[n][1]+keys[n][1])
    if len(serials)!=len(set(serials)) or len({keys[n][2] for n in keys})!=1:
        raise ValueError("serial collision or inconsistent keymap")
    if not (max(pointers[1][1]+keys[1][1])<min(pointers[2][1]+keys[2][1])
            and pointers[2][1][-1]<pointers[4][1][0]
            and keys[2][1][-1]<keys[4][1][0]):
        raise ValueError("cross-connection input order differs")
    return {"seat_reconnect_verified":True,"reused_device_wire_ids":list(next(iter(ids))),
            "dead_grab_release_suppressed_verified":True,"held_key_transfer_verified":True,
            "unfocused_third_client_received_no_input":True,
            "fresh_reconnect_input_verified":True,"input_wire_events":len(serials),
            "physical_input_verified":False}
