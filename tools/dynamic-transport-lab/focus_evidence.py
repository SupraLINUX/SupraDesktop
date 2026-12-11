"""Independent synthetic input oracle; client callbacks and server trace."""
import re

def verify_focus(out,lines):
    expected={
        "a":["E 8 8","B 272 1","M 80 8","B 272 0","L"],
        "b":["E 48 8","B 272 1","B 272 0"],
        "c":["E 8 8","B 272 1","B 272 0"],
    }
    global_order=["1 E 8 8","1 B 272 1","1 M 80 8","1 B 272 0","1 L",
                  "2 E 48 8","2 B 272 1","2 B 272 0","3 E 8 8","3 B 272 1","3 B 272 0"]
    if [x.removeprefix("POINTER ") for x in lines if x.startswith("POINTER ")]!=global_order:
        raise ValueError("unexpected pointer delivery order")
    for ordinal,(name,wanted) in enumerate(expected.items(),1):
        trace=(out/f"{name}.trace").read_text()
        actual=re.findall(r"^SUPRA_POINTER (.+)$",trace,re.M)
        wire=re.findall(r"wl_pointer@\d+\.(enter|leave|motion|button)\(",trace)
        kinds={"E":"enter","L":"leave","M":"motion","B":"button"}
        if actual!=wanted or wire!=[kinds[x[0]] for x in wanted]:
            raise ValueError(f"client {name}: unexpected actual wire events {actual} {wire}")
    for prefix,wanted in (("FOCUS ",["FOCUS 1","FOCUS 2","FOCUS 3"]),
                          ("SEAT_RETIRED ",["SEAT_RETIRED 1 true","SEAT_RETIRED 2 true","SEAT_RETIRED 3 true"]),
                          ("INPUT_DONE ",["INPUT_DONE raise-a","INPUT_DONE focus-b","INPUT_DONE focus-c"])):
        if [x for x in lines if x.startswith(prefix)]!=wanted:
            raise ValueError("invalid canonical focus or retirement")
    order=["FRAME 2 frame-2.rgba","FOCUS 1","FRAME 3 frame-3.rgba",
           "INPUT_DONE raise-a","SEAT_RETIRED 1 true","FOCUS 2",
           "SEAT_RETIRED 2 true","FOCUS 3","SEAT_RETIRED 3 true","SEAT_CLEAN"]
    if sorted(lines.index(x) for x in order)!=[lines.index(x) for x in order]:
        raise ValueError("focus lifecycle out of order")
