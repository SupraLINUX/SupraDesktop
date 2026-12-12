"""Independent synthetic input oracle; client callbacks and server trace."""
import re

def verify_focus(out,lines,host=False,activation=False,interactive=False):
    expected={
        "a":["E 8 8","B 272 1","M 80 8","B 272 0","L"],
        "b":["E 48 8","B 272 1","B 272 0"],
        "c":["E 8 8","B 272 1","B 272 0"],
    }
    global_order=["1 E 8 8","1 B 272 1","1 M 80 8","1 B 272 0","1 L",
                  "2 E 48 8","2 B 272 1","2 B 272 0","3 E 8 8","3 B 272 1","3 B 272 0"]
    if interactive:
        expected["b"]=["E 48 8","B 272 1","L","E 32 8"]
        i=global_order.index("2 B 272 0")
        global_order[i:i+1]=["2 L","2 E 32 8"]
    if [x.removeprefix("POINTER ") for x in lines if x.startswith("POINTER ")]!=global_order:
        raise ValueError("unexpected pointer delivery order")
    for ordinal,(name,wanted) in enumerate(expected.items(),1):
        trace=(out/f"{name}.trace").read_text()
        actual=re.findall(r"^SUPRA_POINTER (.+)$",trace,re.M)
        wire=re.findall(r"wl_pointer@\d+\.(enter|leave|motion|button)\(",trace)
        kinds={"E":"enter","L":"leave","M":"motion","B":"button"}
        if actual!=wanted or wire!=[kinds[x[0]] for x in wanted]:
            raise ValueError(f"client {name}: unexpected actual wire events {actual} {wire}")
    if host:
        from host_input import verify_host
        input_done=verify_host(out,lines,interactive)
        # First group contains four host events; identify its last release
        # by its position in the ordered input completion sequence.
        first_group_end=[i for i,x in enumerate(lines) if x.startswith("INPUT_DONE ")][3]
    else:
        input_done=["INPUT_DONE raise-a","INPUT_DONE focus-b","INPUT_DONE focus-c"]
        first_group_end=lines.index(input_done[0])
    for prefix,wanted in (("FOCUS ",["FOCUS 1","FOCUS 2","FOCUS 3"]),
                          ("SEAT_RETIRED ",["SEAT_RETIRED 1 false" if activation else "SEAT_RETIRED 1 true","SEAT_RETIRED 2 true","SEAT_RETIRED 3 true"]),
                          ("INPUT_DONE ",input_done)):
        if [x for x in lines if x.startswith(prefix)]!=wanted:
            raise ValueError("invalid canonical focus or retirement")
    order=["FRAME 2 frame-2.rgba","FOCUS 1","FRAME 3 frame-3.rgba",
           "SEAT_RETIRED 1 true","FOCUS 2",
           "SEAT_RETIRED 2 true","FOCUS 3","SEAT_RETIRED 3 true","SEAT_CLEAN"]
    if activation:
        order=["FRAME 2 frame-2.rgba","FOCUS 1","FRAME 3 frame-3.rgba","FOCUS 2",
               "FRAME 4 frame-4.rgba","SEAT_RETIRED 1 false","SEAT_RETIRED 2 true",
               "FOCUS 3","SEAT_RETIRED 3 true","SEAT_CLEAN"]
    if not lines.index("FRAME 3 frame-3.rgba")<first_group_end<lines.index("SEAT_RETIRED 1 false" if activation else "SEAT_RETIRED 1 true"):
        raise ValueError("raise group completion out of order")
    if sorted(lines.index(x) for x in order)!=[lines.index(x) for x in order]:
        raise ValueError("focus lifecycle out of order")
