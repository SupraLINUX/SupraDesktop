"""Independent host/inner callback, actual keymap and wire oracle."""
import re

STEPS={
    "raise-a":[(("Shift_L",True),["K 42 1","M 1 0 0 0"])],
    "focus-b":[(("Shift_L",False),["K 42 0","M 0 0 0 0"]),
               (("a",True),["K 30 1"]),(("a",False),["K 30 0"])],
    "focus-c":[(("b",True),["K 48 1"]),(("b",False),["K 48 0"])],
}
def steps(command): return STEPS[command]
def callback_records(trace):
    result=[]
    for kind,tail in re.findall(r"^SUPRA_KEY_([ELKM]) (.+)$",trace.read_text(),re.M):
        args=tail.split()
        # Discard transport-local serial and surface ID only; surface
        # identity is checked separately against each client's wire trace.
        payload=args[2:] if kind in "EL" else args[1:]
        result.append(" ".join([kind,*payload]))
    return result
def initial_records(trace):
    records=callback_records(trace)
    if not records or records[0]!="E" or len(records)<2 or any(x!="M 0 0 0 0" for x in records[1:]):
        raise ValueError(f"unexpected initial outer keyboard focus: {records}")
    return records
def verify_trace(trace,wanted):
    actual=callback_records(trace)
    if actual!=wanted: raise ValueError(f"{trace.name}: keyboard callbacks {actual} != {wanted}")
    text=trace.read_text()
    wire=re.findall(r"wl_keyboard@\d+\.(keymap|enter|leave|key|modifiers)\(",text)
    names={"E":"enter","L":"leave","K":"key","M":"modifiers"}
    if wire!=["keymap"]+[names[x[0]] for x in wanted]:
        raise ValueError(f"{trace.name}: keyboard wire mismatch {wire}")
    surface=re.findall(r"wl_compositor@\d+\.create_surface\(new id wl_surface@(\d+)\)",text)
    if len(surface)!=1: raise ValueError("unexpected fixture surface count")
    if any(s!=surface[0] for s in re.findall(r"^SUPRA_KEY_[EL] \d+ (\d+)",text,re.M)):
        raise ValueError("keyboard delivered to wrong surface")
def verify_keyboard(out,lines,activation=False):
    events=[e for items in STEPS.values() for _,ev in items for e in ev]
    if [x for x in lines if x.startswith("INPUT_DONE key ")]!=["INPUT_DONE key "+e for e in events]:
        raise ValueError("host keyboard forwarding loss or duplication")
    trace=out/"outer.trace"
    actual=callback_records(trace)
    index=actual.index(events[0])
    initial=actual[:index]
    if len(initial)<2 or initial[0]!="E" or any(x!="M 0 0 0 0" for x in initial[1:]):
        raise ValueError("bad initial host keyboard state")
    if actual[index:] not in (events,events+["L"]):
        raise ValueError("bad host key sequence")
    verify_trace(trace,actual)
    expected={
        "a":["E","M 0 0 0 0","K 42 1","M 1 0 0 0"],
        "b":["E 42","M 1 0 0 0","K 42 0","M 0 0 0 0","K 30 1","K 30 0"],
        "c":["E","M 0 0 0 0","K 48 1","K 48 0"],
    }
    if activation: expected["a"].append("L")
    map_bytes=(out/"host.keymap").read_bytes()
    if not 1<len(map_bytes)<=1048576 or map_bytes[-1]!=0: raise ValueError("bad host keymap")
    wanted_global=[]
    for ordinal,(name,wanted) in enumerate(expected.items(),1):
        verify_trace(out/f"{name}.trace",wanted)
        if (out/f"{name}.keymap").read_bytes()!=map_bytes: raise ValueError("different actual keymap")
        if f"KEYMAP {ordinal} {len(map_bytes)}" not in lines: raise ValueError("missing keymap FD evidence")
        wanted_global.extend(f"KEY {ordinal} {x}" for x in wanted)
    if [x for x in lines if x.startswith("KEY ")]!=wanted_global or lines.count("KEYBOARD_CLEAN")!=1:
        raise ValueError("wrong canonical key delivery")
    order=["KEY 1 K 42 1","KEY 1 L","KEY 2 E 42","KEY 2 K 42 0","SEAT_RETIRED 1 false",
           "SEAT_RETIRED 2 true","KEY 3 E"] if activation else [
           "KEY 1 K 42 1","SEAT_RETIRED 1 true","KEY 2 E 42","KEY 2 K 42 0","SEAT_RETIRED 2 true","KEY 3 E"]
    if sorted(lines.index(x) for x in order)!=[lines.index(x) for x in order]:
        raise ValueError("held key or retirement ordering mismatch")
