"""Strict two-epoch trace oracle for the controlled same-buffer remap."""
import re
from evidence import EVENT


def ref(args, interface):
    match = re.search(r"\b"+interface+r"[#@](\d+)", args)
    if not match:
        raise ValueError("Missing resource reference")
    return match[1]


def verify_lifecycle(trace):
    expected = ["empty", "configure", "ack", "attach", "commit", "release",
                "frame", "unmap", "empty", "configure", "ack", "attach",
                "commit", "release", "frame", "unmap", "destroy"]
    seen = []
    surface = xdg = buffer = pending = callback = None
    serials = []
    for line in trace.splitlines():
        m = EVENT.search(line)
        if not m:
            continue
        interface, oid, event, args = m.groups()
        req = "->" in line[:m.start()]
        if interface == "wl_display" and event == "error":
            raise ValueError("Protocol error")
        if req and interface == "wl_compositor" and event == "create_surface":
            if surface is not None:
                raise ValueError("Unexpected second surface")
            surface = ref(args, "wl_surface")
        elif req and interface == "xdg_wm_base" and event == "get_xdg_surface":
            if ref(args,"wl_surface") != surface or xdg is not None:
                raise ValueError("Incorrect role")
            xdg = ref(args,"xdg_surface")
        elif req and interface == "wl_shm_pool" and event == "create_buffer":
            if buffer is not None or not re.search(r",\s*0,\s*160,\s*96,\s*640,\s*1$",args):
                raise ValueError("Expected one fixed buffer lifetime")
            buffer = ref(args,"wl_buffer")
        elif not req and interface == "xdg_surface" and event == "configure":
            if oid != xdg or args in serials:
                raise ValueError("Invalid configure epoch")
            serials.append(args)
            seen.append("configure")
        elif req and interface == "xdg_surface" and event == "ack_configure":
            if oid != xdg or not serials or args != serials[-1]:
                raise ValueError("Stale configure acknowledgment")
            seen.append("ack")
        elif req and interface == "wl_surface" and oid == surface:
            if event == "attach":
                if args.startswith(("nil","null")):
                    pending = "unmap"
                else:
                    if buffer is None or ref(args,"wl_buffer") != buffer:
                        raise ValueError("Unexpected buffer")
                    pending = "commit"
                    seen.append("attach")
            elif event == "frame":
                if callback is not None:
                    raise ValueError("Overlapping callback")
                callback = ref(args,"wl_callback")
            elif event == "commit":
                if pending == "commit" and callback is None:
                    raise ValueError("Missing callback request")
                seen.append(pending or "empty")
                pending = None
        elif not req and interface == "wl_buffer" and event == "release":
            if oid != buffer:
                raise ValueError("Foreign buffer release")
            seen.append("release")
        elif not req and interface == "wl_callback" and event == "done" and oid == callback:
            seen.append("frame")
            callback = None
        elif req and interface == "wl_buffer" and event == "destroy":
            if oid != buffer:
                raise ValueError("Foreign buffer destroyed")
            seen.append("destroy")
    if seen != expected or len(serials)!=2 or callback is not None:
        raise ValueError(f"Unexpected remap lifecycle: {seen}")
