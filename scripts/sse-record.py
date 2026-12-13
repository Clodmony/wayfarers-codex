"""Records the DLL server's event stream with arrival times (test runs).

    python3 -I scripts/sse-record.py <port> <out file> [events...]

Connects to http://127.0.0.1:<port>/events (again whenever the connection
drops, e.g. before the server is up) and appends one line per event:
`<unix ms> <event> <data>`. Only the events named are written (all if
none are named). Runs until it is stopped.
"""
import http.client
import sys
import time

port, out, wanted = int(sys.argv[1]), sys.argv[2], set(sys.argv[3:])
with open(out, "a", buffering=1) as f:
    while True:
        try:
            c = http.client.HTTPConnection("127.0.0.1", port, timeout=30)
            c.request("GET", "/events", headers={"Host": f"localhost:{port}"})
            r = c.getresponse()
            if r.status != 200:
                raise OSError(f"status {r.status}")
            event = ""
            while True:
                line = r.fp.readline()
                if not line:
                    break
                line = line.decode("utf-8", "replace").rstrip("\n")
                if line.startswith("event: "):
                    event = line[7:].strip()
                elif line.startswith("data: ") and (not wanted or event in wanted):
                    f.write(f"{int(time.time() * 1000)} {event} {line[6:]}\n")
        except (OSError, http.client.HTTPException):
            pass
        time.sleep(1)
