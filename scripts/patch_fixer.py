import json
import os
import shutil
import subprocess
import sys
import time
import urllib.request

REPO_DIR = os.path.expanduser("~/.apex_repo")
HOME = os.path.expanduser("~")
TARGETS = [
    "ai-ui.sh", "ai-fix.py", "ai-audit.py", "ai-gen.py",
    "aifix.sh", "aiaudit.sh", "aigen.sh", "aiclip.sh", "aigithook.sh",
    "scripts/project_fixer.py"
]
URL = "http" + chr(58) + "//localhost" + chr(58) + "8080/v1/chat/completions"

def run(cmd, cwd=REPO_DIR):
    return subprocess.run(cmd, check=False, shell=True, cwd=cwd, capture_output=True, text=True)

def sync_repo():
    os.makedirs(os.path.join(REPO_DIR, "scripts"), exist_ok=True)
    if not os.path.exists(os.path.join(REPO_DIR, ".git")):
        run("git init -b main && git config user.email apex@s20.local && git config user.name ApexMeta")
    for rel in TARGETS:
        src = os.path.join(HOME, rel)
        dst = os.path.join(REPO_DIR, rel)
        if os.path.exists(src):
            shutil.copy2(src, dst)
    run("git add -A && git commit -m checkpoint --allow-empty")

def ask_architect(goal, target_rel, code_text, telemetry):
    prompt = (
        f"You are the Apex Workstation Meta-Architect on an unrooted 12GB Snapdragon 865 S20 Ultra.\n"
        f"Evolution Goal: {goal}\n"
        f"Target File: {target_rel}\n"
        f"<recent_telemetry>\n{telemetry[-1200:]}\n</recent_telemetry>\n"
        f"<current_code>\n{code_text}\n</current_code>\n"
        f"Upgrade {target_rel} to achieve the goal while keeping all CLI flags, localhost:8080 endpoints, and existing behavior intact. "
        f"Return ONLY the complete updated file inside a single markdown code block."
    )
    payload = json.dumps({
        "model": "qwen3-8b-abliterated",
        "messages": [
            {"role": "system", "content": "Think carefully step by step, then return ONLY the complete upgraded file inside a single markdown code block."},
            {"role": "user", "content": prompt}
        ],
        "temperature": 0.2,
        "max_tokens": 4096,
        "stream": True
    }).encode()
    req = urllib.request.Request(URL, data=payload, headers={"Content-Type": "application/json"})
    chunks = []
    think_count = 0
    with urllib.request.urlopen(req, timeout=900) as res:
        for raw in res:
            line = raw.decode("utf-8", errors="ignore").strip()
            if not line.startswith("data: ") or line == "data: [DONE]":
                continue
            delta = json.loads(line[6:]).get("choices", [{}])[0].get("delta", {})
            rtok = delta.get("reasoning_content") or ""
            tok = delta.get("content") or ""
            if rtok:
                think_count += 1
                if think_count % 25 == 0:
                    print("t", end="", flush=True)
            if tok:
                chunks.append(tok)
                if len(chunks) % 25 == 0:
                    print(".", end="", flush=True)
    print(f" [thought:{think_count} tok | code:{len(chunks)} tok]", flush=True)
    text = "".join(chunks)
    if "</think>" in text:
        text = text.split("</think>").pop(-1).strip()
    if "```" in text:
        blocks = text.split("```")
        if len(blocks) >= 3:
            blocks.pop(0)
            lines = blocks.pop(0).splitlines()
            if lines and not lines.copy().pop(0).strip().startswith(("#", "import", "from", "def", "class", "C=")):
                lines.pop(0)
            text = "\n".join(lines).strip()
    return text.strip()

def verify_sandbox(rel):
    path = os.path.join(REPO_DIR, rel)
    if rel.endswith(".sh"):
        r = run(f"bash -n {path}")
        return r.returncode == 0, r.stderr
    if rel.endswith(".py"):
        r = run(f"python3 -m py_compile {path}")
        return r.returncode == 0, r.stderr
    return True, ""

def main():
    print("\033[1;36m=== APEX SELF-EVOLVING GIT SANDBOX ===\033[0m")
    sync_repo()
    print("Available targets:")
    for idx, t in enumerate(TARGETS, 1):
        print(f"  ({idx}) {t}")
    choice = input("Select target number (default 2 = ai-fix.py): ").strip() or "2"
    target_rel = TARGETS.copy().pop(int(choice) - 1) if choice.isdigit() and 1 <= int(choice) <= len(TARGETS) else "ai-fix.py"
    goal = input("Evolution goal (blank = auto-optimize speed, error handling & memory): ").strip()
    if not goal:
        goal = "Optimize performance, error resilience, and edge-case safety without breaking any existing CLI arguments."

    telemetry = ""
    for logf in ["llama.log", "swarm_events.jsonl"]:
        lp = os.path.join(HOME, logf)
        if os.path.exists(lp):
            with open(lp, encoding="utf-8", errors="replace") as lf:
                telemetry += f"--- {logf} ---\n" + lf.read()[-800:] + "\n"

    if target_rel.endswith(".py"):
        os.system("~/ai-ui.sh daemon 8b")
    run("git checkout -B evolve/candidate")
    sandbox_file = os.path.join(REPO_DIR, target_rel)
    with open(sandbox_file, encoding="utf-8") as sf:
        old_code = sf.read()
    print(f"\033[1;33m[EVOLVING]\033[0m Synthesizing upgrade for {target_rel} via localhost:8080...")
    new_code = ask_architect(goal, target_rel, old_code, telemetry)

    if len(new_code.splitlines()) < max(5, int(len(old_code.splitlines()) * 0.6)):
        print("\033[1;31m[ROLLBACK]\033[0m Candidate output looked truncated. Sandbox discarded.")
        run("git checkout main && git branch -D evolve/candidate")
        sys.exit(1)

    with open(sandbox_file, "w") as f:
        f.write(new_code + "\n")

    ok, err = verify_sandbox(target_rel)
    if not ok:
        print(f"\033[1;31m[ROLLBACK]\033[0m Verification failed:\n{err}\nMain workstation untouched.")
        run("git checkout main && git branch -D evolve/candidate")
        sys.exit(1)

    diff = run("git diff").stdout
    print(f"\033[1;32m[VERIFIED]\033[0m Sandbox checks passed! Diff preview:\n{diff[:1000]}")
    confirm = input("Promote verified upgrade to live workstation? (Y/n): ").strip().lower()
    if confirm in ("", "y", "yes"):
        shutil.copy2(sandbox_file, os.path.join(HOME, target_rel))
        run("git add -A && git commit -m evolved && git checkout main && git merge evolve/candidate")
        with open(os.path.join(HOME, "swarm_events.jsonl"), "a") as ev:
            ev.write(json.dumps({"SelfEvolved": {"target": target_rel, "goal": goal, "ts": time.strftime("%Y-%m-%d %H:%M:%S")}}) + "\n")
        print(f"\033[1;32m[PROMOTED]\033[0m {target_rel} upgraded & logged to swarm_events.jsonl!")
    else:
        run("git checkout main && git branch -D evolve/candidate")
        print("Upgrade discarded.")

if __name__ == "__main__":
    main()
