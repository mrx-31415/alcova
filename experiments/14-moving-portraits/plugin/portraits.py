"""The moving-portraits worker: protocol 1 from experiment 13, the input and result of docs/v1/plugin-media.md.

It says it is ready at once and loads its models with the first job, as loading takes longer than Alcova waits for
ready. One job at a time; a cancel is noticed between steps.
"""
import json
import os
import queue
import sys
import threading
import time
import traceback

import cv2

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from moving import engine  # noqa: E402

# The store is ours to keep below what the manifest asks for. Alcova doesn't say how much was granted, so this
# repeats the manifest; the oldest analyses go first.
STORE_LIMIT = 1_800_000_000
# Part of each stored analysis's name. Raised when an older analysis would be wrong now; old ones age out of the store.
ANALYSIS = 2

out_lock = threading.Lock()
# Only protocol lines may reach Alcova: libraries that print (FasterLivePortrait does, and C code may write to
# descriptor 1 directly) would end the worker. So the protocol keeps a copy of stdout, and stdout becomes stderr.
PROTOCOL = os.fdopen(os.dup(1), 'w', buffering=1)
os.dup2(2, 1)
sys.stdout = sys.stderr


def say(m):
    with out_lock:
        PROTOCOL.write(json.dumps(m) + '\n')
        PROTOCOL.flush()


class Cancelled(Exception):
    pass


def tidy_store(store):
    files = [os.path.join(store, f) for f in os.listdir(store) if f.endswith('.npz')]
    files.sort(key=os.path.getmtime)
    total = sum(os.path.getsize(f) for f in files)
    while files and total > STORE_LIMIT:
        f = files.pop(0)
        total -= os.path.getsize(f)
        os.remove(f)


class Worker:
    def __init__(self):
        self.models = None
        self.smile = None
        self.inbox = queue.Queue()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in sys.stdin:
            try:
                self.inbox.put(json.loads(line))
            except ValueError:
                pass
        self.inbox.put(None)

    def run(self):
        say({'type': 'ready', 'protocol': 1})
        while (m := self.inbox.get()) is not None:
            if m.get('type') != 'start':
                continue                      # a cancel for a job that is over
            job = m['job']
            try:
                media = self.job(job, m.get('input') or {}, m.get('settings') or {})
                say({'type': 'result', 'job': job, 'media': media})
            except Cancelled:
                say({'type': 'cancelled', 'job': job})
            except Exception as e:           # noqa: BLE001: the job fails, the worker stays
                traceback.print_exc(file=sys.stderr)
                say({'type': 'error', 'job': job, 'message': f'{type(e).__name__}: {e}'[:300]})

    def step(self, job, done, note=None, picture=None, out=None):
        """Progress, and the place where a cancel takes effect. A picture (RGB) is written whole before it is named."""
        while True:
            try:
                m = self.inbox.get_nowait()
            except queue.Empty:
                break
            if m is None or (m.get('type') == 'cancel' and m.get('job') == job):
                raise Cancelled
        m = {'type': 'progress', 'job': job, 'done': round(done, 3)}
        if note:
            m['note'] = note
        if picture is not None and out:
            part = os.path.join(out, 'step.part.jpg')
            h, w = picture.shape[:2]
            small = cv2.resize(picture, (320, max(2, round(h * 320 / w)))) if w > 320 else picture
            if cv2.imwrite(part, cv2.cvtColor(small, cv2.COLOR_RGB2BGR), [cv2.IMWRITE_JPEG_QUALITY, 80]):
                os.replace(part, os.path.join(out, 'step.jpg'))
                m['picture'] = 'step.jpg'
        say(m)

    def job(self, job, inp, raw_settings):
        settings = engine.Settings.of(raw_settings)
        store, out, photo_hash = inp['store'], inp['out'], inp['photo_hash']
        os.makedirs(store, exist_ok=True)
        # The version changes when an analysis made before would be wrong now: 2 mends black cut-outs (see matte).
        cached = os.path.join(store, f'{photo_hash}.{ANALYSIS}.npz')
        if os.path.exists(cached):
            look = engine.load(cached)
            os.utime(cached)
        else:
            self.step(job, 0.02, 'Loading the models' if self.models is None else 'Reading the photo')
            if self.models is None:
                t = time.time()
                self.models = engine.Models()
                print(f'models loaded in {time.time() - t:.1f} s', file=sys.stderr, flush=True)
            self.step(job, 0.1)
            bgr = cv2.imread(inp['photo'], cv2.IMREAD_COLOR)
            if bgr is None:
                raise ValueError("the photo couldn't be read")
            look = engine.analyse(self.models, bgr, lambda d, note=None, picture=None: self.step(job, 0.1 + 0.6 * d, note, picture, out))
            engine.save(look, cached)
            tidy_store(store)
        self.step(job, 0.75)
        if look.nothing:
            return None
        keys = None
        if not settings.smile and self.smile is not None:
            # LivePortrait and PyTorch hold about 3 GB: let them go once the smile is turned off.
            self.smile = None
            import gc
            gc.collect()
        if settings.smile and 'blink' in look.moves:
            keys = self.smile_keys(job, look, store, photo_hash)
        var = engine.Variation(engine.seed_of(photo_hash))
        frames = engine.render(look, settings, var, keys)
        self.step(job, 0.9, 'Encoding the loop', frames[len(frames) // 4], out)
        engine.encode(frames, os.path.join(out, 'clip.mp4'), settings.fps)
        return {'file': 'clip.mp4'}

    def smile_keys(self, job, look, store, photo_hash):
        """The soft smile needs the separate download (see README). Without it the loop is made without one."""
        try:
            from moving import smile
        except ImportError:
            return None
        if not smile.installed():
            return None
        if self.smile is None:
            self.smile = smile.Smile()
        self.step(job, 0.78)
        return self.smile.keys(look, os.path.join(store, photo_hash + '.smile.npz'))


if __name__ == '__main__':
    w = Worker()
    w.run()
    if w.models is not None:
        w.models.close()
