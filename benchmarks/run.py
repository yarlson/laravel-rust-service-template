#!/usr/bin/env python3
"""
Reproducible HTTP benchmark suite for `laravel-rust-service-template` with optional
apples-to-apples comparison against `node-service-template`.

Requires:
  - `oha` (https://github.com/hatoo/oha)
  - Running local stack: `(cd apps/service && docker compose up -d --wait)`
  - Built Rust release binary: `cargo build --release --bin service --locked`
  - Optional Node.js template built for production (`--node-repo /path/to/node-service-template`)
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import statistics
import subprocess
import tempfile
import threading
import time
import urllib.request
from pathlib import Path

RUST_REPO = Path(__file__).resolve().parents[1]
RUST_BIN = RUST_REPO / "target/release/service"
PUB_KEY_PATH = RUST_REPO / "apps/service/tests/keys/jwtRS256-testing.key.pub"
PRIV_KEY_PATH = RUST_REPO / "apps/service/tests/keys/jwtRS256-testing.key"


def run_cmd(cmd: list[str], **kwargs) -> subprocess.CompletedProcess[str]:
    return subprocess.run(cmd, check=True, text=True, capture_output=True, **kwargs)


def generate_shared_jwt() -> str:
    res = run_cmd(
        [
            str(RUST_BIN),
            "jwt:generate",
            "--private-key",
            str(PRIV_KEY_PATH),
            "--public-key",
            str(PUB_KEY_PATH),
            "--sub",
            "bench-user",
        ],
        cwd=str(RUST_REPO / "apps/service"),
        env={**os.environ, "APP_ENV": "testing", "LOG_LEVEL": "error"},
    )
    lines = res.stdout.splitlines()
    for idx, line in enumerate(lines):
        if line.strip() == "JWT:" and idx + 1 < len(lines):
            return lines[idx + 1].strip()
    raise RuntimeError(f"Could not parse JWT from output:\n{res.stdout}\n{res.stderr}")


def dir_size_bytes(path: Path) -> int:
    res = run_cmd(["du", "-sk", str(path)])
    return int(res.stdout.split()[0]) * 1024


def wait_for_live(url: str, timeout_s: float = 25.0) -> float:
    t0 = time.perf_counter()
    deadline = t0 + timeout_s
    while time.perf_counter() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=1.0) as resp:
                if resp.status == 200:
                    return (time.perf_counter() - t0) * 1000.0
        except Exception:
            pass
        time.sleep(0.002)
    raise RuntimeError(f"Timed out waiting for {url}")


def sample_pid(pid: int) -> tuple[float, float] | None:
    """Returns `(rss_mb, cpu_pct)` for `pid` via `ps`."""
    try:
        out = subprocess.check_output(
            ["ps", "-o", "rss=,pcpu=", "-p", str(pid)],
            text=True,
            stderr=subprocess.DEVNULL,
        ).strip()
        if not out:
            return None
        rss_kb, cpu_pct = out.split()
        return (float(rss_kb) / 1024.0, float(cpu_pct))
    except Exception:
        return None


class ResourceSampler:
    def __init__(self, pid: int, interval_s: float = 0.15):
        self.pid = pid
        self.interval_s = interval_s
        self.samples: list[dict[str, float]] = []
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._loop, daemon=True)
        self._t0 = 0.0

    def start(self) -> None:
        self._t0 = time.perf_counter()
        self._thread.start()

    def _loop(self) -> None:
        while not self._stop.is_set():
            sample = sample_pid(self.pid)
            if sample is not None:
                self.samples.append(
                    {
                        "t": round(time.perf_counter() - self._t0, 3),
                        "rss_mb": round(sample[0], 2),
                        "cpu_pct": round(sample[1], 1),
                    }
                )
            self._stop.wait(self.interval_s)

    def stop(self) -> dict:
        self._stop.set()
        self._thread.join(timeout=2.0)
        if not self.samples:
            return {
                "avg_rss_mb": 0.0,
                "peak_rss_mb": 0.0,
                "avg_cpu_pct": 0.0,
                "peak_cpu_pct": 0.0,
                "series": [],
            }
        rss_vals = [x["rss_mb"] for x in self.samples]
        cpu_vals = [x["cpu_pct"] for x in self.samples]
        steady_cpu = cpu_vals[1:] if len(cpu_vals) > 3 else cpu_vals
        return {
            "avg_rss_mb": round(statistics.mean(rss_vals), 2),
            "peak_rss_mb": round(max(rss_vals), 2),
            "avg_cpu_pct": round(statistics.mean(steady_cpu), 1),
            "peak_cpu_pct": round(max(cpu_vals), 1),
            "series": self.samples,
        }


def stop_proc(proc: subprocess.Popen) -> None:
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)


def run_oha(
    url: str,
    *,
    connections: int = 64,
    duration: str = "10s",
    method: str = "GET",
    headers: list[str] | None = None,
    qps: int | None = None,
    latency_correction: bool = False,
    body_file: Path | None = None,
    pid: int | None = None,
) -> dict:
    cmd = [
        "oha",
        "--no-tui",
        "--output-format",
        "json",
        "-c",
        str(connections),
        "-z",
        duration,
        "-m",
        method,
    ]
    if qps is not None:
        cmd += ["-q", str(qps)]
    if latency_correction:
        cmd += ["--latency-correction"]
    for header in headers or []:
        cmd += ["-H", header]
    if body_file is not None:
        cmd += ["-D", str(body_file)]
    cmd.append(url)

    sampler = ResourceSampler(pid) if pid is not None else None
    if sampler:
        sampler.start()
    res = subprocess.run(cmd, text=True, capture_output=True)
    resources = sampler.stop() if sampler else None

    if res.returncode != 0:
        raise RuntimeError(f"oha failed ({res.returncode}): {res.stderr}\n{res.stdout}")

    data = json.loads(res.stdout)
    summary = data["summary"]
    pct = data["latencyPercentiles"]
    codes = data["statusCodeDistribution"]

    rps = float(summary["requestsPerSec"])
    avg_cpu = resources["avg_cpu_pct"] if resources else 0.0
    rps_per_core = round(rps / (avg_cpu / 100.0), 1) if avg_cpu > 0 else 0.0
    peak_rss = resources["peak_rss_mb"] if resources else 0.0

    return {
        "rps": round(rps, 1),
        "rpm": round(rps * 60.0),
        "success_rate": round(float(summary["successRate"]), 4),
        "total_requests": sum(int(v) for v in codes.values()),
        "status_codes": codes,
        "latency_ms": {
            "avg": round(float(summary["average"]) * 1000.0, 3),
            "min": round(float(summary["fastest"]) * 1000.0, 3),
            "p50": round(float(pct["p50"]) * 1000.0, 3),
            "p90": round(float(pct["p90"]) * 1000.0, 3),
            "p95": round(float(pct["p95"]) * 1000.0, 3),
            "p99": round(float(pct["p99"]) * 1000.0, 3),
            "p99_9": round(float(pct.get("p99.9", pct["p99"])) * 1000.0, 3),
            "max": round(float(summary["slowest"]) * 1000.0, 3),
        },
        "resources": resources,
        "rps_per_core": rps_per_core,
        "rps_per_mb_rss": round(rps / peak_rss, 1) if peak_rss > 0 else 0.0,
    }


def seed_user(base_url: str, jwt: str, email: str) -> str:
    body = json.dumps(
        {
            "name": "Benchmark User",
            "age": 32,
            "email": email,
            "internalNote": "bench-tier-1",
        }
    ).encode()
    req = urllib.request.Request(
        f"{base_url}/users",
        data=body,
        method="POST",
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {jwt}",
            "x-api-audience": "internal",
        },
    )
    with urllib.request.urlopen(req, timeout=5) as resp:
        assert resp.status == 201, f"Expected 201, got {resp.status}"
        return json.loads(resp.read().decode())["data"]["id"]


def make_rust_env(pub_pem: str, port: int, db_url: str, redis_url: str) -> dict[str, str]:
    flattened = pub_pem.strip().replace("\n", "||")
    return {
        **os.environ,
        "APP_NAME": "laravel-rust-service-template",
        "APP_ENV": "production",
        "APP_DEBUG": "false",
        "APP_URL": f"http://127.0.0.1:{port}",
        "BASE_URL": f"http://127.0.0.1:{port}",
        "SERVER_HOST": "127.0.0.1",
        "SERVER_PORT": str(port),
        "APP_VERSION": "bench",
        "GIT_COMMIT_SHA": "bench",
        "LOG_CHANNEL": "stderr",
        "LOG_LEVEL": "warn",
        "LOG_FORMAT": "json",
        "JWT_PUBLIC_KEY": flattened,
        "DB_CONNECTION": "postgres",
        "DATABASE_URL": db_url,
        "CACHE_STORE": "redis",
        "REDIS_URL": redis_url,
        "REDIS_DB": "0",
        "REDIS_CACHE_DB": "1",
        "REDIS_KEY_PREFIX": "rust-bench:",
        "SCHEDULER_REDIS_URL": redis_url,
        "BULLMQ_ENABLED": "false",
        "AMQP_ENABLED": "false",
        "SNS_SQS_ENABLED": "false",
        "OTEL_SDK_DISABLED": "true",
        "BUGSNAG_ENABLED": "false",
        "AMPLITUDE_ENABLED": "false",
        "PYROSCOPE_ENABLED": "false",
        "HEALTHCHECKS_ENABLED": "true",
        "METRICS_ENABLED": "false",
    }


def make_node_env(pub_pem: str, port: int, db_url: str) -> dict[str, str]:
    return {
        **os.environ,
        "NODE_ENV": "production",
        "APP_ENV": "production",
        "APP_VERSION": "bench",
        "GIT_COMMIT_SHA": "bench",
        "APP_PORT": str(port),
        "APP_BIND_ADDRESS": "127.0.0.1",
        "BASE_URL": f"http://127.0.0.1:{port}",
        "LOG_LEVEL": "warn",
        "METRICS_ENABLED": "false",
        "JWT_PUBLIC_KEY": pub_pem,
        "DATABASE_URL": db_url,
        "REDIS_HOST": "127.0.0.1",
        "REDIS_PORT": "6379",
        "REDIS_KEY_PREFIX": "node-bench:",
        "REDIS_PASSWORD": "sOmE_sEcUrE_pAsS",
        "REDIS_USE_TLS": "false",
        "SCHEDULER_REDIS_HOST": "127.0.0.1",
        "SCHEDULER_REDIS_PORT": "6379",
        "SCHEDULER_REDIS_KEY_PREFIX": "node-bench-sched:",
        "SCHEDULER_REDIS_PASSWORD": "sOmE_sEcUrE_pAsS",
        "SCHEDULER_REDIS_USE_TLS": "false",
        "AMQP_HOSTNAME": "127.0.0.1",
        "AMQP_PORT": "5672",
        "AMQP_USERNAME": "guest",
        "AMQP_PASSWORD": "guest",
        "AMQP_USE_TLS": "false",
        "AWS_REGION": "eu-central-1",
        "AWS_ENDPOINT": "http://127.0.0.1:4566",
        "AWS_ACCESS_KEY_ID": "dummyId",
        "AWS_SECRET_ACCESS_KEY": "dummyKey",
        "SAMPLE_FAKE_STORE_BASE_URL": "http://127.0.0.1:1",
        "DELETE_OLD_USERS_JOB_PERIOD_IN_SECS": "60000",
        "PROCESS_LOGS_FILES_JOB_PERIOD_IN_SECS": "60000",
        "SEND_EMAILS_JOB_CRON": "0 0 1 1 *",
        "OTEL_ENABLED": "false",
        "BUGSNAG_ENABLED": "false",
        "AMPLITUDE_ENABLED": "false",
        "PYROSCOPE_ENABLED": "false",
    }


def benchmark_target(
    name: str,
    cmd: list[str],
    cwd: Path,
    env: dict[str, str],
    port: int,
    jwt: str,
    *,
    connections: int,
    write_connections: int,
    duration: str,
    fixed_qps: int,
    cold_start_runs: int,
    tmp_dir: Path,
) -> dict:
    base_url = f"http://127.0.0.1:{port}"
    print(f"\n=== Benchmarking {name} ({base_url}) ===", flush=True)

    cold_starts_ms: list[float] = []
    idle_rss_mb = 0.0
    for idx in range(cold_start_runs):
        proc = subprocess.Popen(
            cmd, cwd=str(cwd), env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE
        )
        try:
            ms = wait_for_live(f"{base_url}/live")
            cold_starts_ms.append(round(ms, 2))
            if idx == cold_start_runs - 1:
                time.sleep(1.5)
                sample = sample_pid(proc.pid)
                if sample:
                    idle_rss_mb = round(sample[0], 2)
        except Exception:
            err = proc.stderr.read().decode() if proc.stderr else ""
            stop_proc(proc)
            raise RuntimeError(f"{name} failed to start:\n{err}") from None
        stop_proc(proc)
        time.sleep(0.3)

    cold_start_median_ms = round(statistics.median(cold_starts_ms), 1)
    print(
        f"  Cold start: median={cold_start_median_ms}ms (runs={cold_starts_ms}), idle RSS={idle_rss_mb} MB",
        flush=True,
    )

    proc = subprocess.Popen(
        cmd, cwd=str(cwd), env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE
    )
    try:
        wait_for_live(f"{base_url}/live")
        time.sleep(1.0)
        sample = sample_pid(proc.pid)
        if sample:
            idle_rss_mb = round(sample[0], 2)

        user_id = seed_user(base_url, jwt, f"seed-{name}-{int(time.time())}@bench.example.com")
        auth_headers = [f"Authorization: Bearer {jwt}", "x-api-audience: internal"]

        # Verify GET /users/{id} before measuring.
        req = urllib.request.Request(
            f"{base_url}/users/{user_id}",
            headers={"Authorization": f"Bearer {jwt}", "x-api-audience": "internal"},
        )
        with urllib.request.urlopen(req, timeout=5) as resp:
            assert resp.status == 200
            got = json.loads(resp.read().decode())
            assert got["data"]["id"] == user_id
            assert got["data"]["internalNote"] == "bench-tier-1"

        # S1: GET /live
        print(f"  [S1] GET /live (c={connections}, {duration})...", flush=True)
        run_oha(f"{base_url}/live", connections=connections, duration="3s")
        s1 = run_oha(f"{base_url}/live", connections=connections, duration=duration, pid=proc.pid)
        assert s1["status_codes"].get("200", 0) == s1["total_requests"], f"S1 non-200: {s1['status_codes']}"
        print(
            f"    -> {s1['rps']:,.1f} RPS ({s1['rpm']:,} RPM), p50={s1['latency_ms']['p50']}ms, "
            f"p99={s1['latency_ms']['p99']}ms, CPU={s1['resources']['avg_cpu_pct']}%, "
            f"PeakRSS={s1['resources']['peak_rss_mb']}MB",
            flush=True,
        )

        time.sleep(1.0)

        # S2: GET /users/{id} (JWT + L1/L2 cache)
        print(f"  [S2] GET /users/{{id}} (JWT + L1/L2 cache, c={connections}, {duration})...", flush=True)
        run_oha(f"{base_url}/users/{user_id}", connections=connections, duration="3s", headers=auth_headers)
        s2 = run_oha(
            f"{base_url}/users/{user_id}",
            connections=connections,
            duration=duration,
            headers=auth_headers,
            pid=proc.pid,
        )
        assert s2["status_codes"].get("200", 0) == s2["total_requests"], f"S2 non-200: {s2['status_codes']}"
        print(
            f"    -> {s2['rps']:,.1f} RPS ({s2['rpm']:,} RPM), p50={s2['latency_ms']['p50']}ms, "
            f"p99={s2['latency_ms']['p99']}ms, CPU={s2['resources']['avg_cpu_pct']}%, "
            f"PeakRSS={s2['resources']['peak_rss_mb']}MB",
            flush=True,
        )

        time.sleep(1.0)

        # S3: Fixed open-loop RPS with coordinated-omission latency correction
        print(
            f"  [S3] GET /users/{{id}} fixed {fixed_qps:,} RPS (--latency-correction, {duration})...",
            flush=True,
        )
        run_oha(
            f"{base_url}/users/{user_id}",
            connections=connections,
            duration="2s",
            qps=fixed_qps,
            latency_correction=True,
            headers=auth_headers,
        )
        s3 = run_oha(
            f"{base_url}/users/{user_id}",
            connections=connections,
            duration=duration,
            qps=fixed_qps,
            latency_correction=True,
            headers=auth_headers,
            pid=proc.pid,
        )
        assert s3["status_codes"].get("200", 0) == s3["total_requests"], f"S3 non-200: {s3['status_codes']}"
        print(
            f"    -> {s3['rps']:,.1f} RPS, p50={s3['latency_ms']['p50']}ms, p95={s3['latency_ms']['p95']}ms, "
            f"p99={s3['latency_ms']['p99']}ms, p99.9={s3['latency_ms']['p99_9']}ms, CPU={s3['resources']['avg_cpu_pct']}%",
            flush=True,
        )

        time.sleep(1.0)

        # S4: PATCH /users/{id} (JWT + validation + Postgres UPDATE + Redis invalidation)
        print(
            f"  [S4] PATCH /users/{{id}} (JWT + Postgres UPDATE + Redis inval., c={write_connections}, {duration})...",
            flush=True,
        )
        patch_body = tmp_dir / f"patch_{name}.json"
        patch_body.write_text('{"name":"Updated Bench User"}')
        write_headers = auth_headers + ["Content-Type: application/json"]
        run_oha(
            f"{base_url}/users/{user_id}",
            connections=write_connections,
            duration="2s",
            method="PATCH",
            headers=write_headers,
            body_file=patch_body,
        )
        s4 = run_oha(
            f"{base_url}/users/{user_id}",
            connections=write_connections,
            duration=duration,
            method="PATCH",
            headers=write_headers,
            body_file=patch_body,
            pid=proc.pid,
        )
        assert s4["status_codes"].get("204", 0) == s4["total_requests"], f"S4 non-204: {s4['status_codes']}"
        print(
            f"    -> {s4['rps']:,.1f} RPS ({s4['rpm']:,} RPM), p50={s4['latency_ms']['p50']}ms, "
            f"p99={s4['latency_ms']['p99']}ms, CPU={s4['resources']['avg_cpu_pct']}%, "
            f"PeakRSS={s4['resources']['peak_rss_mb']}MB",
            flush=True,
        )

        return {
            "cold_start_ms": cold_start_median_ms,
            "cold_start_runs_ms": cold_starts_ms,
            "idle_rss_mb": idle_rss_mb,
            "scenarios": {
                "live_max": s1,
                "auth_read_max": s2,
                "auth_read_fixed_qps": s3,
                "auth_write_pg": s4,
            },
        }
    finally:
        stop_proc(proc)


def detect_hardware() -> str:
    if platform.system() == "Darwin":
        brand = run_cmd(["sysctl", "-n", "machdep.cpu.brand_string"]).stdout.strip()
        ncpu = int(run_cmd(["sysctl", "-n", "hw.ncpu"]).stdout.strip())
        mem_gb = round(int(run_cmd(["sysctl", "-n", "hw.memsize"]).stdout.strip()) / (1024**3))
        return f"{brand} ({ncpu} cores, {mem_gb} GB RAM)"
    return f"{platform.processor() or platform.machine()} ({os.cpu_count()} cores)"


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Benchmark laravel-rust-service-template (and optionally node-service-template).")
    parser.add_argument(
        "--node-repo",
        type=Path,
        default=Path(os.environ["NODE_SERVICE_TEMPLATE_DIR"])
        if os.environ.get("NODE_SERVICE_TEMPLATE_DIR")
        else None,
        help="Optional path to a built node-service-template checkout for head-to-head comparison.",
    )
    parser.add_argument("--duration", default="10s", help="Measured duration per scenario (default: 10s).")
    parser.add_argument("--connections", type=int, default=64, help="Concurrent connections for read scenarios (default: 64).")
    parser.add_argument("--write-connections", type=int, default=32, help="Concurrent connections for write scenario (default: 32).")
    parser.add_argument("--fixed-qps", type=int, default=2000, help="Fixed open-loop QPS for S3 latency-corrected test (default: 2000).")
    parser.add_argument("--cold-start-runs", type=int, default=5, help="Fresh spawns for median cold start (default: 5).")
    parser.add_argument(
        "--rust-db-url",
        default="postgresql://serviceuser:pass@127.0.0.1:5432/service_db_test",
        help="PostgreSQL URL for Rust service.",
    )
    parser.add_argument(
        "--node-db-url",
        default="postgresql://serviceuser:pass@127.0.0.1:5432/service_db?application_name=node_bench",
        help="PostgreSQL URL for Node.js service.",
    )
    parser.add_argument(
        "--redis-url",
        default="redis://:sOmE_sEcUrE_pAsS@127.0.0.1:6379",
        help="Redis URL for Rust service.",
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=RUST_REPO / "benchmarks/results/latest.json",
        help="Output JSON path (default: benchmarks/results/latest.json).",
    )
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    if not RUST_BIN.exists():
        raise SystemExit(
            f"Missing release binary at {RUST_BIN}. Run `cargo build --release --bin service --locked` first."
        )

    pub_pem = PUB_KEY_PATH.read_text()

    print("Applying Rust migrations to PostgreSQL...", flush=True)
    run_cmd(
        [str(RUST_BIN), "migrate", "--force"],
        cwd=str(RUST_REPO / "apps/service"),
        env=make_rust_env(pub_pem, 3000, args.rust_db_url, args.redis_url),
    )

    jwt = generate_shared_jwt()

    footprint_mb: dict[str, float] = {
        "rust_release_binary": round(RUST_BIN.stat().st_size / (1024 * 1024), 2),
    }

    meta: dict = {
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "hardware": detect_hardware(),
        "os": f"{platform.system()} {platform.release()} ({platform.machine()})",
        "load_generator": run_cmd(["oha", "--version"]).stdout.strip(),
        "rust_toolchain": run_cmd(["rustc", "--version"]).stdout.strip(),
        "footprint_mb": footprint_mb,
    }

    results: dict = {"meta": meta, "targets": {}}

    with tempfile.TemporaryDirectory(prefix="laravel-rust-bench-") as tmp:
        tmp_dir = Path(tmp)

        results["targets"]["rust"] = benchmark_target(
            "rust",
            [str(RUST_BIN)],
            RUST_REPO / "apps/service",
            make_rust_env(pub_pem, 3000, args.rust_db_url, args.redis_url),
            3000,
            jwt,
            connections=args.connections,
            write_connections=args.write_connections,
            duration=args.duration,
            fixed_qps=args.fixed_qps,
            cold_start_runs=args.cold_start_runs,
            tmp_dir=tmp_dir,
        )

        if args.node_repo is not None:
            node_entry = args.node_repo / "apps/service/dist/server.js"
            if not node_entry.exists():
                raise SystemExit(
                    f"Missing Node.js build at {node_entry}. Build node-service-template first."
                )

            meta["node_version"] = run_cmd(["node", "-v"]).stdout.strip()
            footprint_mb["node_dist"] = round(
                (
                    dir_size_bytes(args.node_repo / "apps/service/dist")
                    + dir_size_bytes(args.node_repo / "packages/api-contracts/dist")
                )
                / (1024 * 1024),
                2,
            )
            footprint_mb["node_modules"] = round(
                dir_size_bytes(args.node_repo / "node_modules") / (1024 * 1024),
                2,
            )

            time.sleep(2.0)
            results["targets"]["nodejs"] = benchmark_target(
                "nodejs",
                ["node", str(node_entry)],
                args.node_repo / "apps/service",
                make_node_env(pub_pem, 3001, args.node_db_url),
                3001,
                jwt,
                connections=args.connections,
                write_connections=args.write_connections,
                duration=args.duration,
                fixed_qps=args.fixed_qps,
                cold_start_runs=args.cold_start_runs,
                tmp_dir=tmp_dir,
            )

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(results, indent=2) + "\n")
    print(f"\nSaved benchmark results to {args.output}", flush=True)


if __name__ == "__main__":
    main()
