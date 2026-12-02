# Benchmarks

Reproducible production-mode benchmark harness comparing `laravel-rust-service-template` (and optionally [`node-service-template`](https://github.com/lokalise/node-service-template)) using [`oha`](https://github.com/hatoo/oha) with HDR latency histograms, warmup phases, and coordinated-omission-corrected fixed-rate load testing.

## Prerequisites

- [`oha`](https://github.com/hatoo/oha) (`brew install oha` or `cargo install oha`)
- Python 3.10+
- Docker (`apps/service/docker-compose.yml`)

## Usage

### 1. Start the shared local infrastructure

```sh
(cd apps/service && docker compose up -d --wait)
```

### 2. Build the Rust release binary

```sh
cargo build --release --bin service --locked
```

### 3. Run the benchmark suite

Rust only:

```sh
python3 benchmarks/run.py
```

Head-to-head against a local built `node-service-template` checkout (after running Drizzle migrations on `service_db` and building `dist/server.js`):

```sh
python3 benchmarks/run.py --node-repo /path/to/node-service-template
```

Results are written to `benchmarks/results/latest.json` (gitignored).

### 4. Tear down infrastructure

```sh
(cd apps/service && docker compose down -v)
```

## Scenarios Measured

1. **Cold start & Idle RSS:** 5 fresh spawns timed to first `HTTP 200` on `GET /live`, plus settled RSS memory.
2. **S1 (`GET /live`):** Shallow liveness probe at 64 concurrent connections (`10s` after `3s` warmup) — raw HTTP/router/middleware throughput, CPU%, and peak RSS.
3. **S2 (`GET /users/:id`):** Authenticated cached read with 4096-bit RS256 Bearer JWT + `x-api-audience: internal` + L1/L2 cache at 64 connections (`10s` after `3s` warmup).
4. **S3 (`GET /users/:id` @ fixed 2,000 RPS):** Open-loop fixed-rate test with `oha --latency-correction` (`10s` after `2s` warmup) — coordinated-omission-free tail latency (`p50`/`p95`/`p99`/`p99.9`).
5. **S4 (`PATCH /users/:id`):** Authenticated write with RS256 JWT + input validation + PostgreSQL `SELECT`/`UPDATE` + Redis `DEL` & Pub/Sub invalidation at 32 connections (`10s` after `2s` warmup).
