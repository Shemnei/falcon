"""Measure the offline organization fixture over loopback, using Python 3."""

import json
import math
import os
import platform
import subprocess
from pathlib import Path
import sys
import time
from urllib.request import Request, urlopen


def measure(endpoint, body=None, repeats=4):
    request = Request(
        f"http://127.0.0.1:{port}/api/{endpoint}",
        data=json.dumps(body).encode() if body is not None else None,
        headers={"Content-Type": "application/json", "X-Falcon-Request": "1"},
    )
    times = []
    for _ in range(repeats):
        start = time.perf_counter()
        with urlopen(request, timeout=60) as response:
            payload = response.read()
        times.append(round(1000 * (time.perf_counter() - start), 2))
    warm = sorted(times[1:])
    summary = ""
    if warm:
        p50, p95 = (warm[math.ceil(len(warm) * p) - 1] for p in (0.50, 0.95))
        summary = f"warm p50/p95 ({p50}, {p95})"
    print(endpoint, body or "", len(payload), "bytes", repeats, "requests",
          times[0], "first ms", summary, flush=True)
    return json.loads(payload)


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 4398
    state = measure("state")
    snapshot = state["data"]["snapshot"]
    if not state["settings"]["demo_mode"] or (
        snapshot["repository_count"], snapshot["item_count"]
    ) != (500, 250_000):
        sys.exit("Start Falcon with the organization fixture before measuring.")

    if "--rich" in sys.argv:
        print(platform.platform(), os.cpu_count(), "CPUs", flush=True)
        if Path("/proc/cpuinfo").exists():
            print(next(line for line in Path("/proc/cpuinfo").read_text().splitlines()
                       if line.startswith("model name")), flush=True)
        measure("query", {"include_done": True}, 21)
        measure("delivery/matrix", repeats=21)
        repo = "delivery/repositories?repo=org%2Frepo-0"
        overview = measure(repo, repeats=21)["repositories"][0]
        assert overview["upcoming"]["investigation"]["previous"] == "v200"
        measure(repo + "&kind=releases&page=1", repeats=21)
        measure(repo + "&kind=deployments&environment=production&page=1", repeats=21)
        measure("sync/jobs", repeats=21)
        measure("metrics?start=2026-10-19&end=2026-11-17&dimension=Pull+requests", repeats=21)
        measure("dependencies?perspective=services", repeats=21)
        subprocess.run(["node", "web/measure.mjs", str(port)], check=True)
        status = Path(f"/proc/{os.getppid()}/status")
        if status.exists():
            print([line for line in status.read_text().splitlines() if line.startswith(("VmRSS", "VmHWM"))])
        sys.exit()

    measure("query", {"include_done": True})
    scope = {"source": "GitHub", "scope": "org/repo-0"}
    measure("query", {"include_done": True, "collection": scope})
    measure("item?id=github%3Aorg%2Frepo-0%23451")
    measure("delivery/matrix")
    measure("delivery/repositories?repo=org%2Frepo-0")
    metrics = "metrics?start=2026-10-19&end=2026-11-17"
    pulls = "&dimension=Pull+requests"
    measure(metrics)
    measure("inbox")
    measure(metrics + pulls)
    measure("palette", {"text": "integration"})
    measure(metrics + pulls + "&prMeasure=Lines+added&pulls.sort=added")

    # Changing the date range replaces the single cached timeline. Prime it
    # with a different range so even the first measured request is a miss.
    measure("metrics?start=2026-10-20&end=2026-11-18" + pulls, repeats=1)
    for day in range(17, 11, -1):
        measure(f"metrics?start=2026-10-{day + 2}&end=2026-11-{day}" + pulls)
    measure("sync/jobs")
    measure("scopes")
    measure("dependencies?perspective=services")
