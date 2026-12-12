"""Independent real right-edge resize wire and canonical state oracle."""
import re

def verify_interactive(out,lines):
    trace=(out/"b.trace").read_text()
    presses=re.findall(r"wl_pointer@\d+\.button\((\d+), \d+, 272, 1\)",trace)
    if len(presses)!=1: raise ValueError("missing real initiating button serial")
    serial=int(presses[0])
    requests=[int(s) for s in re.findall(r"xdg_toplevel@\d+\.resize\(wl_seat@\d+, (\d+), 8\)",trace)]
    if requests!=[serial-1,serial,serial,serial]: raise ValueError("wrong actual resize wire requests")
    expected=[f"INTERACTIVE_REQUEST 2 {s} {v}" for s,v in [(serial-1,0),(serial,1),(serial,0),(serial,0)]]
    actual=[x for x in lines if x.startswith("INTERACTIVE_REQUEST ")]
    if actual!=expected: raise ValueError("invalid resize authorization decisions")
    offers=["INTERACTIVE_OFFER 2 3 64 48 1","INTERACTIVE_OFFER 2 4 48 48 0"]
    commits=["INTERACTIVE_COMMIT 2 3 1 3 48 32","INTERACTIVE_COMMIT 2 4 0 4 48 32"]
    if [x for x in lines if x.startswith("INTERACTIVE_OFFER ")]!=offers: raise ValueError("resize offer mismatch")
    if [x for x in lines if x.startswith("INTERACTIVE_COMMIT ")]!=commits: raise ValueError("resize commit mismatch")
    if re.findall(r"^SUPRA_RESIZE_CONFIG (.+)$",trace,re.M)!=["2 64 0","3 48 1","4 48 0"]:
        raise ValueError("unexpected real XDG resizing state")
    if re.findall(r"^SUPRA_RESIZE_END_COMMIT (.+)$",trace,re.M)!=["48"]: raise ValueError("missing final state commit")
    geometry=[x.split()[1:2]+x.split()[3:] for x in lines if x.startswith("GEOMETRY ")]
    if geometry!=[["1","2","64","32"],["2","2","64","32"],["2","3","48","32"],["3","2","64","32"]]:
        raise ValueError("wrong committed geometry")
    order=["FRAME 4 frame-4.rgba",expected[0],"POINTER 2 L",expected[1],expected[2],offers[0],
           "INPUT_DONE host M 64 8",commits[0],"FRAME 5 frame-5.rgba",
           "POINTER 2 E 32 8",offers[1],expected[3],commits[1],"FRAME 6 frame-6.rgba"]
    # Duplicate denied request appears twice: use its first and last exact occurrence.
    positions=[max(i for i,line in enumerate(lines) if line==x) if j==11 else lines.index(x) for j,x in enumerate(order)]
    if positions!=sorted(positions) or len(set(positions))!=len(positions):
        raise ValueError("resize did not follow live press/motion/release boundaries")
    # The compositor must own the device during the drag, not merely
    # calculate geometry while forwarding normal client pointer motion.
    pointer=re.findall(r"wl_pointer@\d+\.(enter|leave|motion|button)\(",trace)
    if pointer!=["enter","button","leave","enter"]:
        raise ValueError("device focus was not transferred to compositor during resize")
    for serial,attached in [(3,True),(4,False)]:
        ack=re.search(r"xdg_surface@\d+\.ack_configure\("+str(serial)+r"\)",trace)
        if not ack: raise ValueError("missing resize ack")
        tail=trace[ack.end():]
        commit=re.search(r"wl_surface@\d+\.commit\(",tail)
        if not commit or bool(re.search(r"wl_surface@\d+\.attach\(",tail[:commit.start()]))!=attached:
            raise ValueError("wrong resize attachment transaction")
