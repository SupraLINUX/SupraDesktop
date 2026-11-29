"""Exact trusted-policy evidence for real imported client windows.
This does not verify wl_seat events or physical devices."""
def verify(out):
    expected={"stacked":"target=B local=3,1 overlap=B focus=B\n",
              "reversed":"target=A local=27,10 overlap=A focus=A\n",
              "retired":"target=B local=3,1 overlap=B focus=B\n",
              "updated":"target=B local=3,1 overlap=B focus=B\n",
              "unmapped":"focus=none\n"}
    for name,data in expected.items():
        if (out/f"input-{name}.txt").read_text()!=data:
            raise ValueError("Incorrect canonical input policy: "+name)
    return {"real_client_hit_test_policy_verified":True,"canonical_focus_raise_verified":True,
            "focus_cleared_on_disconnect_and_unmap_verified":True,
            "physical_input_verified":False,"wayland_seat_wire_verified":False}
