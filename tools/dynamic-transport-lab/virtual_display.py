"""Disposable Xvfb is ONLY a private CI input stimulus for Weston.

The actual app speaks Wayland; no X11 library in SupraDesktop.
Never inherit or address the runner/user's existing DISPLAY.
"""
import os
import select
import subprocess

class VirtualDisplay:
    def __init__(self,out,env):
        self.out=out
        self.env={k:v for k,v in env.items() if k not in ("DISPLAY","XAUTHORITY")}
        self.process=None
        self.log=None
        self.display=None

    def start(self):
        read,write=os.pipe()
        try:
            self.log=(self.out/"xvfb.log").open("w")
            self.process=subprocess.Popen(
                ["Xvfb","-displayfd",str(write),"-screen","0","800x600x24","-nolisten","tcp","-noreset"],
                pass_fds=(write,),stdout=self.log,stderr=self.log,env=self.env)
        finally:
            os.close(write)
        try:
            if not select.select([read],[],[],10)[0]:
                raise TimeoutError("private Xvfb startup")
            raw=os.read(read,64).decode("ascii").strip()
            if not raw.isdecimal() or self.process.poll() is not None:
                raise RuntimeError("invalid private Xvfb display")
            self.display=":"+raw
            self.env["DISPLAY"]=self.display
            (self.out/"virtual-display.txt").write_text(self.display+"\n")
            return dict(self.env)
        finally:
            os.close(read)

    def _run(self,*args):
        if self.process is None or self.process.poll() is not None or self.env.get("DISPLAY")!=self.display:
            raise RuntimeError("private display not alive")
        subprocess.run(["xdotool",*args],env=self.env,check=True,timeout=5,
                       stdout=subprocess.DEVNULL)

    def move(self,x,y):
        if not (0<=x<800 and 0<=y<600):
            raise ValueError("outside virtual output")
        self._run("mousemove",str(x),str(y))

    def button(self,pressed):
        self._run("mousedown" if pressed else "mouseup","1")

    def key(self,name,pressed):
        if name not in ("Shift_L","a","b"):
            raise ValueError("unsupported private keyboard stimulus")
        self._run("keydown" if pressed else "keyup",name)

    def close(self):
        if self.process is not None and self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait(timeout=3)
        if self.log is not None:
            self.log.close()
