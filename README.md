# APEX Autonomous Verification & Rust Swarm Engine

**Deterministic, Air-Gapped AI Code Auditing, Auto-Fixing & Formal Verification (Rust + Lean 4)**

APEX replaces bloated, unpredictable Python agent frameworks with compiled Rust agent binaries, deterministic compiler gates, and formal mathematical verification via **Lean 4**. Built on **12-Factor Agent** principles, APEX runs 100% offline on edge ARM64 hardware—or scales effortlessly to enterprise GPU clusters via any OpenAI-compatible `:8080` endpoint.

---

## Why APEX Exists
Most AI coding tools hallucinate fixes, bloat context windows, and leak proprietary source code to third-party cloud APIs. APEX solves all three:
* **Zero Cloud Data Leakage:** Runs completely air-gapped on local hardware (`llama.cpp` / speculative decoding) or inside your private VPC.
* **Sub-40ms Rust Orchestration:** Compiled Rust binaries (`artos_kernel`, `swarm_core`, `myagent`) eliminate Python runtime overhead and cold-start lag.
* **Mathematical Proof Over "Vibes":** Every AI-generated patch must pass a deterministic compiler/AST gate **and** formal theorem verification in **Lean 4** before touching a Git commit.

---

## Verified Hardware & Latency Benchmarks
Tested end-to-end on constrained **ARM64 edge hardware** (8-core Snapdragon `aarch64`, 10.6 GB RAM) to prove real-world efficiency without datacenter GPUs (see [`benchmarks/apex_benchmark_report.json`](benchmarks/apex_benchmark_report.json)):

| Subsystem | Binary / Component | Verified Benchmark | Engineering Impact |
| :--- | :--- | :--- | :--- |
| **Agent Kernel** | `artos_kernel` (695 KB Rust) | **17.99 ms** cold start | Instantaneous execution with near-zero memory footprint |
| **Network Recon** | `net-recon` (2.1 MB Rust) | **24.01 ms** cold start | Fast local diagnostics and environment discovery |
| **Swarm Orchestrator** | `myagent` (3.8 MB Rust) | **37.37 ms** cold start | 15x–30x faster initialization than LangChain/CrewAI |
| **Compiler Safety Gate** | AST + `pre-commit` Hook | **90.25 ms** validation | Blocks broken syntax and unverified diffs before commit |
| **Formal Verifier** | Lean 4 (`lean-hub`) | **728.84 ms** *(warm)* / **3.00 s** *(cold)* | Machine-checked mathematical proof verification in <1 second |
| **Local Inference** | Speculative `4B + 0.6B` (`:8080`) | **100% Offline** *(~3.3 GB RAM free)* | Zero API spend; hot-swappable to enterprise vLLM/GPU endpoints |

---

## Architecture (12-Factor Agent Design)

```text
[Git Commit / PR / Webhook Trigger]
               │
               ▼
┌──────────────────────────────┐
│   APEX Rust Swarm Core       │  ◄── Sub-40ms compiled state machine
│  (artos_kernel / myagent)    │      Strict JSON tool schemas (Factor 1 & 4)
└──────────────┬───────────────┘
               │
       ┌───────┴───────┐
       ▼               ▼
┌─────────────┐ ┌──────────────┐
│ AST/Linter  │ │ Lean 4 Prover│  ◄── 90ms syntax gate + 728ms formal proof
│ Safety Gate │ │  (lean-hub)  │
└──────┬──────┘ └──────┬───────┘
       └───────┬───────┘
               ▼
  [Verified Patch / Human Sign-Off]
```

---

## Quick Start & Benchmarking
1. **Launch the APEX Hub:** Run `./start-ai.sh` to boot the local speculative decoding daemon (`:8080`) and interactive Rust swarm menu.
2. **Verify Local Telemetry:** Run `python bench_apex.py` to reproduce hardware, Rust startup, compiler gate, and Lean 4 latency metrics.

---

## Deployment Modes
1. **Air-Gapped Edge / Workstation Mode:** Runs natively on Linux or Android/Termux (`aarch64`) using local quantized speculative decoding (`Qwen3-4B` + `0.6B`) with zero internet access.
2. **Enterprise CI/CD & GPU Mode:** Point `APEX_LLM_ENDPOINT` to an internal vLLM or TensorRT-LLM server to audit pull requests and verify critical invariants at 100+ tokens/sec.

---

## Enterprise Pilots & Custom Integration
Available for custom deployment in **Smart Contract Auditing**, **Safety-Critical Rust/C++ Verification**, and **Air-Gapped Developer Environments**.
