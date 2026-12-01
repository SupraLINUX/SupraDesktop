"""Independent v1 wire and decoded callback oracle for one multi-window client."""
import re
from evidence import EVENT
from lifecycle_evidence import ref
from seat_evidence import seat_identity


def verify(trace,created):
    seat_identity(trace)
    live={}
    slots=iter(enumerate(created,1))
    devices={}
    focus={"wl_pointer":None,"wl_keyboard":None}
    events=[]
    serials=[]
    keyboard_wire=[]
    decoded={}
    map_size=None
    validated=[]
    retired=[]
    for line in trace.splitlines():
        if line.startswith("SUPRA_KEYMAP_OK "):
            validated.append(int(line.split()[1]))
        elif line.startswith("SUPRA_KEY_"):
            fields=line.split()
            values=tuple(map(int,fields[1:]))
            if values[0] in decoded:raise ValueError("duplicate decoded serial")
            decoded[values[0]]=(fields[0][-1],*values[1:])
        m=EVENT.search(line)
        if not m:continue
        iface,oid,name,args=m.groups()
        request="->" in line[:m.start()]
        if request and iface=="wl_seat" and name in ("get_pointer","get_keyboard"):
            dev="wl_"+name.removeprefix("get_")
            if dev in devices:raise ValueError("device recreated")
            devices[dev]=ref(args,dev)
        if request and iface=="wl_compositor" and name=="create_surface":
            slot,sid=next(slots)
            if sid!=ref(args,"wl_surface") or sid in live:raise ValueError("surface mismatch")
            live[sid]=slot
        if request and iface=="wl_surface" and name=="destroy":
            slot=live.pop(oid)
            if slot in focus.values():raise ValueError("focused surface destroyed")
            retired.append(slot)
        if request or iface not in focus:continue
        if devices.get(iface)!=oid:raise ValueError("wrong device resource")
        f=[x.strip() for x in args.split(",")]
        prefix="P" if iface=="wl_pointer" else "K"
        if name=="keymap":
            if iface!="wl_keyboard" or map_size is not None or len(f)!=3 or f[0]!="1":
                raise ValueError("wrong keymap")
            map_size=int(f[2]);continue
        if name!="motion":
            serial=int(f[0])
            serials.append(serial)
        if name in ("enter","leave"):
            sid=ref(f[1],"wl_surface")
            slot=live[sid]
            if name=="enter":
                if focus[iface] is not None:raise ValueError("enter without leave")
                focus[iface]=slot
                if prefix=="P":events.append(("P","E",slot,float(f[2]),float(f[3])))
                else:
                    n=re.fullmatch(r"array\[(\d+)\]",f[2])
                    if n is None:raise ValueError("invalid held array")
                    keyboard_wire.append((serial,"E",int(sid),int(n[1])))
                    events.append(("K","E",slot,int(n[1])))
            else:
                if focus[iface]!=slot:raise ValueError("wrong leave")
                focus[iface]=None
                events.append((prefix,"L",slot))
                if prefix=="K":keyboard_wire.append((serial,"L",int(sid)))
        else:
            slot=focus[iface]
            if slot is None:raise ValueError("unfocused input")
            if prefix=="P" and name=="button":events.append(("P","B",slot,int(f[2]),int(f[3])))
            elif prefix=="P" and name=="motion":events.append(("P","M",slot,float(f[1]),float(f[2])))
            elif prefix=="K" and name=="key":
                values=tuple(map(int,f[2:]))
                keyboard_wire.append((serial,"K",*values))
                events.append(("K","K",slot,*values))
            elif prefix=="K" and name=="modifiers":
                values=tuple(map(int,f[1:]))
                keyboard_wire.append((serial,"M",*values))
                events.append(("K","M",slot,*values))
            else:raise ValueError("unexpected input event")
    expected=[
        ("P","E",1,90,20),("K","E",1,0),("K","M",1,0,0,0,0),("P","B",1,272,1),("K","K",1,42,1),("K","M",1,1,0,0,0),
        ("P","M",1,180,20),("K","L",1),("K","E",2,4),("K","M",2,1,0,0,0),("K","K",2,42,0),("K","M",2,0,0,0,0),
        ("P","B",1,272,0),("P","L",1),("P","E",2,20,20),
        ("P","L",2),("P","E",1,90,20),("K","L",2),("K","E",1,0),("K","M",1,0,0,0,0),("P","B",1,272,1),
        ("P","L",1),("K","L",1),("K","E",2,0),("K","M",2,0,0,0,0),("P","E",2,20,20),
        ("P","L",2),("P","E",3,90,20),("K","L",2),("K","E",3,0),("K","M",3,0,0,0,0),
        ("K","K",3,30,1),("K","K",3,30,0),("P","B",3,272,1),("P","B",3,272,0)]
    if events!=expected:
        raise ValueError(f"incorrect surface focus/grab wire sequence: {events}")
    if serials!=sorted(set(serials)) or map_size is None or validated!=[map_size] or retired!=[1] or set(devices)!=set(focus) or focus!={"wl_pointer":3,"wl_keyboard":3}:
        raise ValueError("wrong serial, keymap or final focus")
    if len(decoded)!=len(keyboard_wire):raise ValueError("missing keyboard callbacks")
    for serial,kind,*values in keyboard_wire:
        if kind=="E":
            sid,size=values
            keys=(42,) if size==4 else ()
            if decoded[serial]!=("E",sid,*keys):raise ValueError("decoded held keys mismatch")
        elif decoded[serial]!=(kind,*values):
            raise ValueError("decoded keyboard mismatch")
    return {"seat_multisurface_verified":True,"single_pointer_keyboard_pair_verified":True,
            "keyboard_focus_transfers_with_held_key_verified":True,"same_client_distinct_surface_grab_verified":True,
            "focused_unmap_leave_before_destroy_verified":True,"unmapped_grab_release_suppressed_verified":True,
            "input_wire_events":len(events),"unique_input_serials":len(serials),"physical_input_verified":False}
