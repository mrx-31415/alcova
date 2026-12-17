"""Everything a Python plugin needs. Answers go out as JSON lines, so plain print() is safe: it goes
to the plugin's log instead."""
import concurrent.futures, json, sys, threading

settings = {}
library = ""
_out, sys.stdout = sys.stdout, sys.stderr
_lock = threading.Lock()


def send(line):
    with _lock:
        _out.write(line + "\n")
        _out.flush()


def run(threads=4, **handlers):
    """run(badges=f, action=f, cover=f): each gets the request's fields as arguments."""
    global library

    def answer(m):
        try:
            send(json.dumps({"id": m["id"], "result": handlers[m["method"]](**m["params"])}))
        except Exception as e:
            print(f"{m['method']}: {e!r}")
            send(json.dumps({"id": m["id"], "error": str(e) or type(e).__name__}))

    with concurrent.futures.ThreadPoolExecutor(threads) as pool:
        for line in sys.stdin:
            m = json.loads(line)
            if m["method"] == "start":
                settings.update(m["params"]["settings"])
                library = m["params"]["library"]
            else:
                pool.submit(answer, m)
