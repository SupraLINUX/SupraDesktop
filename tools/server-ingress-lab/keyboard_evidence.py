"""Require exact real wl_keyboard wire events and decoded enter arrays."""
from evidence import EVENT
from lifecycle_evidence import ref
import re


def events(trace):
    surface = keyboard = None
    wire = []
    decoded = []
    keymaps = []
    for line in trace.splitlines():
        if line.startswith("SUPRA_KEYMAP_OK "):
            keymaps.append(int(line.split()[1]))
        elif line.startswith("SUPRA_KEY_"):
            fields = line.split()
            decoded.append((fields[0][-1], tuple(map(int, fields[1:]))))
        m = EVENT.search(line)
        if not m:
            continue
        interface, oid, name, args = m.groups()
        request = "->" in line[:m.start()]
        if request and interface == "wl_compositor" and name == "create_surface":
            surface = ref(args, "wl_surface")
        if request and interface == "wl_seat" and name == "get_keyboard":
            keyboard = ref(args, "wl_keyboard")
        if interface != "wl_keyboard" or request:
            continue
        if oid != keyboard:
            raise ValueError("Wrong keyboard resource")
        fields = [x.strip() for x in args.split(",")]
        if name == "keymap":
            if len(fields) != 3 or fields[0] != "1":
                raise ValueError("Wrong keymap event")
            wire.append(("map", int(fields[2])))
        elif name == "enter":
            if ref(fields[1], "wl_surface") != surface:
                raise ValueError("Foreign enter surface")
            size = re.fullmatch(r"array\[(\d+)\]", fields[2])
            if size is None:
                raise ValueError("Unexpected key array representation")
            wire.append(("E", int(fields[0]), int(surface), int(size[1])))
        elif name == "leave":
            if ref(fields[1], "wl_surface") != surface:
                raise ValueError("Foreign leave surface")
            wire.append(("L", int(fields[0]), int(surface)))
        elif name == "key":
            wire.append(("K", int(fields[0]), int(fields[2]), int(fields[3])))
        elif name == "modifiers":
            wire.append(("M", *map(int, fields)))
        else:
            raise ValueError("Unexpected keyboard event")
    if keyboard is None or surface is None or len(keymaps) != 1 or not wire or wire[0] != ("map", keymaps[0]):
        raise ValueError("Missing validated keymap")
    if len(wire) != len(decoded)+1:
        raise ValueError("Wire/callback count differs")
    result = []
    serials = []
    for (kind, args), received in zip(decoded, wire[1:]):
        serials.append(args[0])
        if kind == "E":
            serial, target, *keys = args
            if received != ("E", serial, target, 4*len(keys)) or target != int(surface):
                raise ValueError("Enter wire/callback mismatch")
            result.append(("E", *keys))
        else:
            if received != (kind, *args):
                raise ValueError("Wire/callback mismatch")
            result.append((kind,) if kind == "L" else (kind, *args[1:]))
    if serials != sorted(set(serials)):
        raise ValueError("Invalid keyboard serial order")
    return result, serials, keymaps[0]


def verify(a, b, combined=False):
    first, sa, size_a = events(a)
    second, sb, size_b = events(b)
    expected_first = [("E",42),("M",1,0,0,0),("K",30,1)]
    if combined:
        expected_first.extend([("K",31,1),("K",31,0)])
    if first != expected_first:
        raise ValueError(f"Wrong first-client keyboard: {first}")
    if second != [("E",),("M",0,0,0,0),("K",42,1),("M",1,0,0,0),("L",),
                  ("E",30,42),("M",1,0,0,0),("K",30,0),("K",42,0),("M",0,0,0,0),("L",)]:
        raise ValueError(f"Wrong survivor keyboard: {second}")
    if set(sa)&set(sb) or size_a != size_b:
        raise ValueError("Conflicting serials or keymap sizes")
    if not (sb[4]<sa[0]<sa[-1]<sb[5]):
        raise ValueError("Wrong cross-client focus order")
    return {"wayland_keyboard_wire_verified":True,"xkb_v1_keymap_received_verified":True,
            "held_key_focus_transfer_verified":True,"dead_keyboard_target_retirement_verified":True,
            "keyboard_wire_events":len(first)+len(second),"keyboard_keymap_bytes":size_a,
            "physical_input_verified":False,"wayland_seat_wire_verified":False}
