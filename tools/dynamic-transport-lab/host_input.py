"""Host stimuli and independent callback/forwarding oracle."""
import re

STEPS={
    "raise-a":[(("move",8,8),"E 8 8"),(("button",True),"B 272 1"),
               (("move",80,8),"M 80 8"),(("button",False),"B 272 0")],
    "focus-b":[(("button",True),"B 272 1"),(("button",False),"B 272 0")],
    "focus-c":[(("move",8,8),"M 8 8"),(("button",True),"B 272 1"),(("button",False),"B 272 0")],
}
RESIZE_STEPS={
    "raise-a":STEPS["raise-a"],
    "begin-resize":[(("button",True),"B 272 1")],
    "drag-resize":[(("move",64,8),"M 64 8")],
    "end-resize":[(("button",False),"B 272 0")],
    "focus-c":STEPS["focus-c"],
}
def expected_steps(command):
    return RESIZE_STEPS[command] if command in RESIZE_STEPS else STEPS[command]

def callback_records(trace):
    return re.findall(r"^SUPRA_HOST_POINTER (.+)$",trace.read_text(),re.M)

def verify_host(out,lines,interactive=False):
    events=[event for steps in (RESIZE_STEPS if interactive else STEPS).values() for _,event in steps]
    # The final outer unmap may emit a leave, but must not be forwarded
    # after all inner windows have already been retired.
    trace=out/"outer.trace"
    callbacks=callback_records(trace)
    if callbacks not in (events,events+["L"]):
        raise ValueError("wrong actual host callback sequence")
    wire=re.findall(r"wl_pointer@\d+\.(enter|motion|button|leave)\(",trace.read_text())
    kinds={"E":"enter","M":"motion","B":"button","L":"leave"}
    if wire!=[kinds[e[0]] for e in callbacks]:
        raise ValueError("wrong actual host pointer wire sequence")
    expected=["INPUT_DONE host "+event for event in events]
    if [x for x in lines if x.startswith("INPUT_DONE ")]!=expected:
        raise ValueError("host callback was lost or duplicated in forwarding")
    return expected
