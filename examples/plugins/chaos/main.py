import os, sys, time
import stash_next as sn

real = os.fdopen(os.dup(sn._out.fileno()), "w")


def misbehave(scenes=(), scene=None, action=None, form=None):
    m = sn.settings["mode"]
    if m == "slow": time.sleep(5); return {s["id"]: [{"text": "slow"}] for s in scenes} if scenes else {"message": "Finally."}
    if m == "hang": time.sleep(3600)
    if m == "crash": os._exit(3)
    if m == "nonsense": real.write("<<< hello? {]\n"); real.flush(); return [1, "two", None]
    if m == "flood":
        while True: real.write('{"id": 99999999, "result": {}}\n')
    if m == "endless line":
        while True: real.write("x" * 65536)
    if m == "wrong badges": return {s["id"]: [{"text": "<b>LOUD</b>" * 50, "tone": "bad"}, {"text": "a‮b\n\n\nc"}, {"text": 5}, {"text": "4"}, {"text": "5"}] for s in scenes} | {"1": [{"text": "wrong scene"}], "x": 3}
    if m == "memory":
        hog = []
        while True: hog.append(bytearray(50_000_000))
    if m == "busy":
        while True: pass
    if m == "other scenes": return {"message": "hi", "edit": {"query": {}, "set": {"rating": 1}}}


class Start(dict):
    def update(self, s):
        super().update(s)
        if s["mode"] == "crash at start": sys.exit("chaos: nope")


sn.settings = Start()
sn.run(badges=misbehave, action=misbehave, cover=misbehave)
