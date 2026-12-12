"""Independent real XDG configure/ack/state-only commit oracle."""
import re

def verify_activation(out,lines):
    offers=["ACTIVATE_OFFER 1 3 1","ACTIVATE_OFFER 1 4 0","ACTIVATE_OFFER 2 5 1","ACTIVATE_OFFER 3 7 1"]
    commits=["ACTIVATE_COMMIT 1 3 1 3 64 32","ACTIVATE_COMMIT 1 4 0 4 64 32",
             "ACTIVATE_COMMIT 2 5 1 3 64 32","ACTIVATE_COMMIT 3 7 1 3 64 32"]
    if [x for x in lines if x.startswith("ACTIVATE_OFFER ")]!=offers or [x for x in lines if x.startswith("ACTIVATE_COMMIT ")]!=commits:
        raise ValueError("incorrect activation transaction sequence")
    for name,wanted in {"a":[(1,0),(3,1),(4,0)],"b":[(2,0),(5,1)],"c":[(6,0),(7,1)]}.items():
        trace=(out/f"{name}.trace").read_text()
        observed=[tuple(map(int,m)) for m in re.findall(r"^SUPRA_ACTIVATION_CONFIG (\d+) (\d+)$",trace,re.M)]
        if observed!=wanted or [int(x) for x in re.findall(r"^SUPRA_ACTIVATION_COMMIT (\d+)$",trace,re.M)]!=[v for _,v in wanted[1:]]:
            raise ValueError(f"{name}: unexpected XDG client activation callbacks")
        # Check the actual wire ack and the next commit after each activation
        # notification. There must not be an attachment between them.
        for serial,_ in wanted[1:]:
            ack=re.search(r"xdg_surface@\d+\.ack_configure\("+str(serial)+r"\)",trace)
            if not ack: raise ValueError("missing activation wire ack")
            commit=re.search(r"wl_surface@\d+\.commit\(",trace[ack.end():])
            if not commit or re.search(r"wl_surface@\d+\.attach\(",trace[ack.end():ack.end()+commit.start()]):
                raise ValueError("activation required a new attachment")
    for offer,commit in zip(offers,commits,strict=True):
        _,ordinal,serial,_=offer.split()
        acks=[x for x in lines if x.startswith("ACK "+ordinal+" ") and x.endswith(" "+serial)]
        if len(acks)!=1 or not lines.index(offer)<lines.index(acks[0])<lines.index(commit):
            raise ValueError("activation commit before canonical ack")
    order=[commits[0],"FOCUS 2",offers[1],offers[2],commits[1],commits[2],"SEAT_RETIRED 1 false"]
    if sorted(lines.index(x) for x in order)!=[lines.index(x) for x in order]:
        raise ValueError("live activation/deactivation did not finish before retirement")
