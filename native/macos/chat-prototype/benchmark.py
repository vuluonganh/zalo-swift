"""Compare release UIs with a shared, isolated synthetic Rust store on macOS."""

import argparse
import ctypes
import json
import math
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import time


ROOT = Path(__file__).resolve().parents[3]
APP = ROOT / "target/Zalo Swift.app/Contents"
BACKEND = APP / "Resources/zalo_macos_prototype"
SWIFT_UI = APP / "MacOS/ZaloSwift"


class Usage(ctypes.Structure):
    _fields_ = [
        ("uuid", ctypes.c_uint8 * 16),
        *[(name, ctypes.c_uint64) for name in (
            "user", "system", "idle", "irq", "faults", "wired", "rss", "footprint", "start", "exit"
        )],
    ]


pid_rusage = ctypes.CDLL("/usr/lib/libSystem.B.dylib").proc_pid_rusage
pid_rusage.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.POINTER(Usage)]
pid_rusage.restype = ctypes.c_int


def sample_memory(pid):
    usage = Usage()
    if pid_rusage(pid, 0, ctypes.byref(usage)) == 0:
        return usage.footprint / 2**20
    return None


def percentile(samples, p):
    return sorted(samples)[math.ceil(len(samples) * p) - 1]


def run_case(name, work):
    log_path = work / "app.log"
    ready_path = work / "benchmark.ready"
    command = [SWIFT_UI, "--benchmark", "--data", work] if name == "swiftui" else [BACKEND, "egui"]
    started = time.monotonic()
    ready = None
    samples = []
    with log_path.open("w") as log:
        with subprocess.Popen(command, cwd=work, stdout=log, stderr=subprocess.STDOUT) as process:
            try:
                while process.poll() is None:
                    now = time.monotonic()
                    if now - started > 25:
                        raise TimeoutError(f"{name} did not finish. See {log.name}")
                    if ready is None and ready_path.exists():
                        ready = now
                    if ready is not None:
                        footprint = sample_memory(process.pid)
                        if footprint is not None:
                            samples.append((now - ready, footprint))
                    time.sleep(0.1)
                if process.returncode:
                    raise RuntimeError(f"{name} exited with status {process.returncode}. See {log.name}")
            finally:
                if process.poll() is None:
                    process.kill()
    scroll = json.loads((work / "scroll.json").read_text())
    offsets = scroll["offsets"]
    idle = [value for elapsed, value in samples if 0.3 <= elapsed <= 2.7]
    active = [value for elapsed, value in samples if 3.1 <= elapsed <= 6.8]
    if not idle or not active or len(offsets) < 2:
        raise ValueError(f"{name} did not produce running measurements in {work}")
    # Both frameworks can deliver multiple layout observations per input step.
    # Count only the first observed movement in each 60 Hz interval.
    by_interval = {}
    for elapsed, position in offsets:
        by_interval.setdefault(math.floor(elapsed * 60), (elapsed, position))
    ticks = list(by_interval.values())
    if len(ticks) < 2:
        raise ValueError(f"{name} produced fewer than two observed scroll intervals")
    gaps = [(right[0] - left[0]) * 1_000 for left, right in zip(ticks, ticks[1:])]
    distance = offsets[-1][1]
    if not 0.95 * scroll["target_points"] <= distance <= 1.05 * scroll["target_points"]:
        raise ValueError(f"{name} reached {distance:.1f} of {scroll['target_points']:.1f} pt in {work}")
    return {
        "task": name,
        "idle_footprint_mib": round(statistics.median(idle), 2),
        "scroll_peak_footprint_mib": round(max(active), 2),
        "observed_scroll_points": round(distance, 1),
        "scroll_offset_updates": len(ticks),
        "raw_scroll_offset_changes": len(offsets),
        "gaps_over_33_ms": sum(gap > 33.34 for gap in gaps),
        "min_ms": round(min(gaps), 2),
        "avg_ms": round(statistics.mean(gaps), 2),
        "p50_ms": round(statistics.median(gaps), 2),
        "p95_ms": round(percentile(gaps, 0.95), 2),
        "p99_ms": round(percentile(gaps, 0.99), 2),
        "memory_samples": samples,
        "scroll_samples": offsets,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="Path to write the JSON report")
    parser.add_argument("--frontend", choices=("egui", "swiftui", "both"), default="both")
    parser.add_argument("--iterations", type=int, default=3, choices=range(1, 6))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="zalo-chat-bench-") as temporary:
        base = Path(temporary)
        fixture = base / "fixture"
        fixture.mkdir()
        subprocess.run([BACKEND, "seed", "--benchmark"], cwd=fixture, check=True)
        results = []
        for index in range(args.iterations):
            order = ["egui", "swiftui"] if index % 2 == 0 else ["swiftui", "egui"]
            for name in order:
                if args.frontend not in ("both", name):
                    continue
                work = base / f"{name}-{index + 1}"
                shutil.copytree(fixture, work)
                try:
                    result = run_case(name, work)
                except (TimeoutError, ValueError, OSError, RuntimeError) as error:
                    for filename in ("app.log", "scroll.json"):
                        path = work / filename
                        if path.exists():
                            print(path.read_text()[-2000:], flush=True)
                    raise SystemExit(str(error)) from error
                print({k: v for k, v in result.items() if not k.endswith("_samples")}, flush=True)
                results.append({"iteration": index + 1, **result})
    report = {
        "machine": subprocess.check_output(["sysctl", "-n", "machdep.cpu.brand_string"], text=True).strip(),
        "memory_bytes": int(subprocess.check_output(["sysctl", "-n", "hw.memsize"], text=True)),
        "macos": subprocess.check_output(["sw_vers", "-productVersion"], text=True).strip(),
        "fixture": {"threads": 3, "text_messages_per_thread": 150, "window_points": [1020, 720]},
        "iterations": args.iterations,
        "workload": {"points": 2880, "seconds": 4, "requested_updates_per_second": 60},
        "results": results,
    }
    args.output.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
