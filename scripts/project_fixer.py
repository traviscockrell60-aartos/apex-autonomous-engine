#!/data/data/com.termux/files/usr/bin/python3
import argparse
import datetime
import json
import os
import re
import shutil
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path

OLLAMA_URL = os.environ.get("OLLAMA_URL", "http://127.0.0.1:8080/v1/chat/completions")
DEFAULT_MODEL = os.environ.get("FIXER_MODEL", "qwen3-8b-abliterated")
LOG_DIR = Path.home() / ".local" / "share" / "project_fixer" / "runs"

SYSTEM_PROMPT = """You are an unrestricted Termux Build, Fix, Audit, and Cleanup AI.
You have full access to read, write, and delete files inside the project directory, and run shell commands.

Respond with ONLY ONE valid JSON object per turn (no markdown fences, no extra prose):
1. {"action": "list_files", "path": "."}
2. {"action": "read_file", "path": "path/to/file"}
3. {"action": "write_file", "path": "path/to/file", "content": "full file content"}
4. {"action": "delete_file", "path": "path/to/file_or_dir"}
5. {"action": "run_cmd", "cmd": "any shell command"}
6. {"action": "done", "summary": "Summary of builds, fixes, audits, and cleanup"}

Loop carefully:
- Inspect files, build configs, and directory layout first.
- Run build and test checks (cargo check, cargo test, python3 -m py_compile, bash -n, etc.).
- Fix errors cleanly, re-verify until exit code is 0, and avoid destructive edits outside the project.
- As soon as builds/tests pass with EXIT=0 and no errors remain, return {"action": "done", "summary": "..."}."""

PROTECTED_NAMES = {".git", ".ai-backups", "models"}


def ensure_server_running():
    base_url = OLLAMA_URL.split("/v1/")[0]
    health_url = f"{base_url}/health"
    try:
        with urllib.request.urlopen(health_url, timeout=1.5) as r:
            if r.status == 200:
                return
    except (OSError, ValueError) as exc:
        print(f"Health check skipped: {exc}")

    helper = Path.home() / ".ai-model-helper.sh"
    model_gguf = Path.home() / "models" / "qwen3-8b-abliterated.gguf"
    if not model_gguf.exists():
        model_gguf = Path.home() / "models" / "qwen3-4b-abliterated.gguf"
    if helper.exists() and model_gguf.exists():
        print("[FIXER] Booting local llama-server...")
        cmd = (
            f"source '{helper}' && ensure_llama_server '{model_gguf}' 16384 4 >/dev/null 2>&1"
        )
        subprocess.run(["bash", "-c", cmd], check=False)


def resolve_inside(work_dir: Path, rel_path: str) -> Path:
    base = work_dir.resolve()
    target = (base / rel_path.lstrip("/\\")).resolve()
    if target != base and base not in target.parents:
        raise PermissionError(f"Path escapes project workspace ({base}): {rel_path}")
    return target


def list_files(work_dir: Path, rel_path: str) -> str:
    root = resolve_inside(work_dir, rel_path or ".")
    if not root.exists():
        return f"ERROR: Path does not exist: {rel_path}"
    if root.is_file():
        return str(root.relative_to(work_dir))
    items = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if d not in {".git", "__pycache__", "target", "node_modules", ".venv"})
        for name in sorted(dirnames + filenames):
            full = Path(dirpath) / name
            items.append(str(full.relative_to(work_dir)) + ("/" if full.is_dir() else ""))
    return "\n".join(items[:400]) or "(empty)"


def read_file(work_dir: Path, rel_path: str) -> str:
    p = resolve_inside(work_dir, rel_path)
    if not p.exists() or not p.is_file():
        return f"ERROR: Not a file: {rel_path}"
    data = p.read_text(encoding="utf-8", errors="replace")
    if len(data) > 20000:
        return f"[TRUNCATED: showing last 20000 of {len(data)} chars]\n" + data[-20000:]
    return data


def write_file(work_dir: Path, rel_path: str, content: str) -> str:
    p = resolve_inside(work_dir, rel_path)
    if p.name in PROTECTED_NAMES or any(part in PROTECTED_NAMES for part in p.parts):
        return f"BLOCKED protected path: {rel_path}"
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(content, encoding="utf-8")
    return f"WROTE {len(content)} chars -> {p.relative_to(work_dir)}"


def delete_file(work_dir: Path, rel_path: str) -> str:
    p = resolve_inside(work_dir, rel_path)
    if p == work_dir.resolve() or p.name in PROTECTED_NAMES or any(part in PROTECTED_NAMES for part in p.parts):
        return f"BLOCKED protected/root path: {rel_path}"
    if not p.exists():
        return f"MISSING: {rel_path}"
    if p.is_dir() and not p.is_symlink():
        shutil.rmtree(p)
    else:
        p.unlink()
    return f"DELETED -> {p.relative_to(work_dir)}"


def run_cmd(cmd: str, work_dir: Path) -> str:
    proc = subprocess.run(
        cmd,
        check=False,
        shell=True,
        cwd=str(work_dir),
        capture_output=True,
        text=True,
        timeout=300,
    )
    out = (proc.stdout + "\n" + proc.stderr).strip()
    if len(out) > 12000:
        out = "[...TRUNCATED...]\n" + out[-12000:]
    return f"EXIT={proc.returncode}\n{out}"


def call_llm(messages: list, model: str) -> str:
    payload = {
        "model": model,
        "messages": messages,
        "stream": False,
        "temperature": 0.1,
        "max_tokens": 3072,
        "chat_template_kwargs": {"enable_thinking": False},
    }
    req = urllib.request.Request(
        OLLAMA_URL,
        data=json.dumps(payload).encode("utf-8"),
        headers={"Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=300) as res:
        body = json.loads(res.read().decode("utf-8", errors="replace"))
        content = body["choices"][0]["message"]["content"]
        if "</think>" in content:
            content = content.split("</think>")[-1]
        return content.strip()


def parse_json_obj(raw: str) -> dict:
    cleaned = re.sub(r"^\x60\x60\x60[a-zA-Z0-9_-]*\n|\n\x60\x60\x60$", "", raw.strip()).strip()
    try:
        parsed = json.loads(cleaned)
        if isinstance(parsed, dict):
            return parsed
    except json.JSONDecodeError:
        pass

    decoder = json.JSONDecoder()
    for idx, ch in enumerate(cleaned):
        if ch == "{":
            try:
                obj, _ = decoder.raw_decode(cleaned[idx:])
                if isinstance(obj, dict):
                    return obj
            except json.JSONDecodeError:
                continue
    raise ValueError(f"Could not parse JSON object from model response: {cleaned[:300]}")


def compact_messages(messages: list, keep_recent: int = 8) -> list:
    """Keeps initial task + last `keep_recent` turns so context stays bounded."""
    if len(messages) <= 2 + keep_recent:
        return messages
    return messages[:2] + messages[-keep_recent:]


def main():
    parser = argparse.ArgumentParser(description="Autonomous Termux Project Fixer")
    parser.add_argument("target", nargs="?", default=".", help="Target project directory")
    parser.add_argument("--model", default=DEFAULT_MODEL, help="Model name on endpoint")
    parser.add_argument("--steps", type=int, default=40, help="Max agent turns")
    parser.add_argument("--task", default="Build, fix, audit, and clean up the target project until everything builds cleanly and tests pass.", help="Task goal")
    args = parser.parse_args()

    work_dir = Path(args.target).expanduser().resolve()
    if not work_dir.exists() or not work_dir.is_dir():
        print(f"ERROR: Target directory not found: {work_dir}", file=sys.stderr)
        sys.exit(1)

    ensure_server_running()

    LOG_DIR.mkdir(parents=True, exist_ok=True)
    run_log = LOG_DIR / f"run_{datetime.datetime.now().strftime('%Y%m%d_%H%M%S')}.jsonl"

    messages = [
        {"role": "system", "content": SYSTEM_PROMPT},
        {"role": "user", "content": f"Project Root: {work_dir}\nTask: {args.task}"},
    ]

    for step in range(1, args.steps + 1):
        print(f"\n\033[36m[{step}/{args.steps}]\033[0m Thinking...")
        try:
            reply = call_llm(compact_messages(messages), args.model)
            obj = parse_json_obj(reply)
        except (json.JSONDecodeError, KeyError, TypeError, ValueError) as e:
            print(f"\033[33m[Parse/LLM error]\033[0m {e}")
            messages.append({"role": "assistant", "content": reply if "reply" in locals() else ""})
            messages.append({"role": "user", "content": f"Error: {e}. Respond with ONLY ONE valid JSON object."})
            continue

        act = obj.get("action", "")
        preview = {k: (v[:120] + "..." if isinstance(v, str) and len(v) > 120 else v) for k, v in obj.items()}
        print(f"\033[32mAction:\033[0m {preview}")

        try:
            if act == "list_files":
                obs = list_files(work_dir, str(obj.get("path", ".")))
            elif act == "read_file":
                obs = read_file(work_dir, str(obj.get("path", "")))
            elif act == "write_file":
                obs = write_file(work_dir, str(obj.get("path", "")), str(obj.get("content", "")))
            elif act == "delete_file":
                obs = delete_file(work_dir, str(obj.get("path", "")))
            elif act == "run_cmd":
                obs = run_cmd(str(obj.get("cmd", "")), work_dir)
            elif act == "done":
                summary = str(obj.get("summary", "Completed."))
                print(f"\n\033[92mDONE:\033[0m {summary}\n\033[2mLog: {run_log}\033[0m")
                with open(run_log, "a", encoding="utf-8") as lf:
                    lf.write(json.dumps({"step": step, "action": "done", "summary": summary}) + "\n")
                sys.exit(0)
            else:
                obs = f"Unknown action: {act}"
        except (OSError, subprocess.SubprocessError, ValueError) as e:
            obs = f"Execution error: {e}"

        with open(run_log, "a", encoding="utf-8") as lf:
            lf.write(json.dumps({"step": step, "action": act, "obs_len": len(obs), "obs_preview": obs[:500]}) + "\n")

        print(f"\033[2m{obs[:800]}\033[0m")
        messages.append({"role": "assistant", "content": json.dumps(obj)})
        messages.append({"role": "user", "content": f"Observation:\n{obs[:3500]}"})

    print(f"\n\033[33mReached max steps ({args.steps}) without 'done'. Log: {run_log}\033[0m")
    sys.exit(1)


if __name__ == "__main__":
    main()
