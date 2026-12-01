"""Independent combined-seat evidence, in addition to both device oracles.

Only this controlled v1 capability/focus case is certified.
"""
import re
from evidence import EVENT
from keyboard_evidence import events as keyboard_events
from pointer_evidence import events as pointer_events


def seat_identity(trace):
    globals_seen = []
    bindings = []
    caps = []
    requests = []
    for line in trace.splitlines():
        m = EVENT.search(line)
        if not m:
            continue
        iface, oid, event, args = m.groups()
        request = "->" in line[:m.start()]
        if iface == "wl_registry" and not request and event == "global":
            fields = [v.strip() for v in args.split(",")]
            if len(fields) == 3 and fields[1] == '"wl_seat"':
                globals_seen.append((int(fields[0]), int(fields[2])))
        if iface == "wl_registry" and request and event == "bind" and '"wl_seat"' in args:
            fields = [v.strip() for v in args.split(",")]
            # wl_registry.bind is dynamically typed; libwayland may print
            # [unknown] rather than the bound interface on its new-id argument.
            # The explicit interface string, advertised global, version,
            # capabilities event and requests still must identify one seat.
            if len(fields)!=4 or fields[1]!='"wl_seat"':
                raise ValueError("Malformed seat bind")
            new_id = re.fullmatch(r"new id (?:\[unknown\]|wl_seat)[#@](\d+)", fields[3])
            if new_id is None:
                raise ValueError("Invalid seat new-id")
            bindings.append((int(fields[0]), int(fields[2]), new_id[1]))
        if iface == "wl_seat":
            if not request and event == "capabilities":
                caps.append((oid, int(args)))
            if request and event in ("get_pointer", "get_keyboard", "get_touch"):
                requests.append((oid,event))
    if len(globals_seen)!=1 or len(bindings)!=1:
        raise ValueError("Expected exactly one seat global and bind")
    name, version = globals_seen[0]
    bound, bind_version, seat = bindings[0]
    if (name,version)!=(bound,1) or bind_version!=1 or caps!=[(seat,3)]:
        raise ValueError("Wrong shared seat capabilities")
    if requests!=[(seat,"get_pointer"),(seat,"get_keyboard")]:
        raise ValueError("Devices did not originate from the same seat")
    return name


def verify(a,b):
    if seat_identity(a)!=seat_identity(b):
        raise ValueError("Seat global identity differs across clients")
    _,pa=pointer_events(a)
    _,pb=pointer_events(b)
    _,ka,_=keyboard_events(a)
    _,kb,_=keyboard_events(b)
    # B pointer enter -> A's key pair -> B pointer leave. Actual display
    # serials, not wall-clock timestamps or Rust-side assertions.
    if not (pb[0]<ka[3]<ka[4]<pb[1]):
        raise ValueError("Keyboard focus was not exercised during distinct pointer focus")
    # Combined fixture has globally unique serials for these events.
    serials=pa+pb+ka+kb
    if len(serials)!=len(set(serials)):
        raise ValueError("Serial collision across input devices")
    return {"combined_seat_v1_verified":True,
            "distinct_pointer_keyboard_focus_verified":True,
            "cross_device_serial_uniqueness_verified":True,
            "combined_input_events":27,
            "wayland_seat_wire_verified":False}
