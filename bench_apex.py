import os
import re
import time
import json
import shutil
import subprocess
import urllib.request
from pathlib import Path

REPORT_FILE = Path.home() / "apex_benchmark_report.json"

def run_cmd(cmd, timeout=30):
    start = time.perf_counter()
    try:
        proc = subprocess.run(
            cmd, shell=True, capture_output=True, text=True, timeout=timeout
        )
        elapsed = (time.perf_counter() - start) * 1000
        return proc.returncode, proc.stdout.strip(), proc.stderr.strip(), round(elapsed, 2)
    except subprocess.TimeoutExpired:
        return -1, "", "TIMEOUT", round((time.perf_counter() - start) * 1000, 2)
    except Exception as e:
        return -2, "", str(e), 0.0

def test_system_baseline():
    print("\n[1/5] SYSTEM & HARDWARE BASELINE")
    _, cpu, _, _ = run_cmd("uname -m && nproc")
    _, mem, _, _ = run_cmd("free -m | awk 'NR==2{printf \"%sMB free / %sMB total\", $7, $2}'")
    _, disk, _, _ = run_cmd("df -h ~ | awk 'NR==2{print $4 \" available\"}'")
    print(f"  Arch / Cores : {cpu.replace(chr(10), ' | ')}")
    print(f"  Memory       : {mem}")
    print(f"  Storage      : {disk}")
    return {"arch_cores": cpu, "memory": mem, "storage": disk}

def test_inference_daemon():
    print("\n[2/5] LOCAL SPECULATIVE DECODING DAEMON (:8080)")
    url = "http://127.0.0.1:8080/v1/chat/completions"
    payload = json.dumps({
        "model": "qwen3",
        "messages": [{"role": "user", "content": "Return ONLY valid JSON: {\"status\": \"ok\", \"sum\": 4}"}],
        "max_tokens": 40,
        "temperature": 0.0
    }).encode("utf-8")

    req = urllib.request.Request(url, data=payload, headers={"Content-Type": "application/json"})
    start = time.perf_counter()
    try:
        with urllib.request.urlopen(req, timeout=25) as resp:
            raw = resp.read().decode("utf-8")
            elapsed_s = time.perf_counter() - start
            data = json.loads(raw)
            content = data.get("choices", [{}])[0].get("message", {}).get("content", "")
            usage = data.get("usage", {})
            comp_tokens = usage.get("completion_tokens") or max(1, len(content) // 4)
            tps = round(comp_tokens / max(elapsed_s, 0.001), 2)

            # Check Factor 1/4: Strict JSON adherence
            json_valid = False
            try:
                clean = re.sub(r"```json|```", "", content).strip()
                parsed = json.loads(clean)
                json_valid = isinstance(parsed, dict)
            except Exception:
                pass

            print(f"  Status       : ONLINE")
            print(f"  Latency      : {round(elapsed_s * 1000, 1)} ms")
            print(f"  Throughput   : ~{tps} tokens/sec ({comp_tokens} tokens)")
            print(f"  JSON Schema  : {'PASS (Valid JSON)' if json_valid else 'WARN (Non-JSON wrapper)'}")
            return {"status": "online", "latency_ms": round(elapsed_s * 1000, 1), "tps": tps, "json_valid": json_valid}
    except Exception as e:
        print(f"  Status       : OFFLINE / STANDBY ({e})")
        print("  Tip          : Start your daemon (Option 's') before benchmarking LLM speed.")
        return {"status": "offline", "error": str(e)}

def test_rust_swarm():
    print("\n[3/5] RUST SWARM & AGENT BINARIES")
    candidates = [
        Path.home() / "swarm_core",
        Path.home() / "myagent",
        Path.home() / "target/release/swarm_core",
        Path.home() / "target/release/myagent",
        Path.home() / "src/target/release/swarm_core",
    ]
    found = [p for p in candidates if p.exists() and os.access(p, os.X_OK)]
    # Also search shallowly for compiled binaries
    for p in Path.home().glob("**/target/release/*"):
        if p.is_file() and os.access(p, os.X_OK) and not p.suffix:
            if p not in found:
                found.append(p)

    if not found:
        print("  Status       : No compiled Rust release binaries found in default paths.")
        return {"binaries": []}

    results = []
    for bin_path in found[:5]:
        rc, out, err, ms = run_cmd(f'"{bin_path}" --help', timeout=5)
        size_kb = round(bin_path.stat().st_size / 1024, 1)
        print(f"  Binary       : {bin_path.name} ({size_kb} KB) -> Cold startup: {ms} ms (exit={rc})")
        results.append({"name": bin_path.name, "size_kb": size_kb, "startup_ms": ms, "exit_code": rc})
    return {"binaries": results}

def test_autofix_and_git_gate():
    print("\n[4/5] AUTO-FIX COMPILER LOOP & GIT SAFETY GATE")
    # 1. Test Python/Syntax & Linter check speed on a deliberate broken snippet
    tmp_bad = Path.home() / ".apex_bench_broken.py"
    tmp_bad.write_text("def broken(x)\n    return x + 1\n")
    rc, _, _, py_ms = run_cmd(f"python -m py_compile {tmp_bad}")
    tmp_bad.unlink(missing_ok=True)
    syntax_caught = (rc != 0)

    # 2. Check Git pre-commit hooks across local repos
    hooks_found = 0
    for git_dir in Path.home().glob("**/.git"):
        hook = git_dir / "hooks" / "pre-commit"
        if hook.exists():
            hooks_found += 1

    print(f"  Syntax Gate  : {'PASS' if syntax_caught else 'FAIL'} (Caught broken AST in {py_ms} ms)")
    print(f"  Git Hooks    : {hooks_found} active pre-commit safety gate(s) detected")
    return {"syntax_gate_ms": py_ms, "syntax_caught": syntax_caught, "git_hooks": hooks_found}

def test_lean4_prover():
    print("\n[5/5] LEAN 4 FORMAL THEOREM PROVER")
    lean_bin = shutil.which("lean") or str(Path.home() / ".elan/bin/lean")
    if not Path(lean_bin).exists() and not shutil.which("lean"):
        print("  Status       : Lean 4 binary not found in PATH or ~/.elan/bin")
        return {"status": "missing"}

    tmp_lean = Path.home() / ".apex_bench_proof.lean"
    tmp_lean.write_text("theorem apex_sanity (n : Nat) : n + 0 = n := by simp\n")
    rc, out, err, ms = run_cmd(f'"{lean_bin}" "{tmp_lean}"', timeout=30)
    tmp_lean.unlink(missing_ok=True)

    passed = (rc == 0)
    print(f"  Lean Binary  : {lean_bin}")
    print(f"  Proof Verify : {'PASS (Verified n + 0 = n)' if passed else 'FAIL: ' + err} in {ms} ms")
    return {"status": "ok" if passed else "fail", "verify_ms": ms}

def main():
    print("="*60)
    print("  APEX WORKSTATION FULL-STACK BENCHMARK SUITE")
    print("="*60)

    report = {
        "timestamp": time.strftime("%Y-%m-%d %H:%M:%S"),
        "system": test_system_baseline(),
        "inference": test_inference_daemon(),
        "rust_swarm": test_rust_swarm(),
        "safety_gates": test_autofix_and_git_gate(),
        "lean4": test_lean4_prover(),
    }

    REPORT_FILE.write_text(json.dumps(report, indent=2))
    print("\n" + "="*60)
    print(f"  Saved full JSON report -> {REPORT_FILE}")
    print("="*60)

if __name__ == "__main__":
    main()
