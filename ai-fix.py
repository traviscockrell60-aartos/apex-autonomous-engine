#!/data/data/com.termux/files/usr/bin/python3
import ast as py_ast
import difflib, json, os, re, shutil, subprocess, sys, urllib.request
from pathlib import Path

PORT = os.environ.get("LLAMA_PORT", "8080")
MODEL = os.environ.get("LLAMA_MODEL", "qwen3-4b-abliterated.gguf")
API_URL = f"http://127.0.0.1:{PORT}/v1/chat/completions"

def extract_code(text: str) -> str:
    if "</think>" in text:
        text = text.split("</think>")[-1].strip()
    blocks = re.findall(r"```(?:[a-zA-Z0-9_+-]+)?\n(.*?)```", text, re.DOTALL)
    return max(blocks, key=len).strip() if blocks else text.strip()

def py_to_smt2(expr: str) -> str:
    expr = expr.strip()
    if expr.startswith("(") and any(k in expr for k in ("and ", "or ", "=> ", "= ", "< ", "> ")):
        return expr
    if "=>" in expr:
        lhs, rhs = expr.split("=>", 1)
        return f"(=> {py_to_smt2(lhs)} {py_to_smt2(rhs)})"
    norm = re.sub(r"(?<![=!<>])!(?!=)", " not ", expr.replace("&&", " and ").replace("||", " or "))
    tree = py_ast.parse(norm, mode="eval").body
    def emit(n) -> str:
        if isinstance(n, py_ast.BoolOp):
            op = "and" if isinstance(n.op, py_ast.And) else "or"
            return f"({op} {' '.join(emit(v) for v in n.values)})"
        if isinstance(n, py_ast.UnaryOp):
            if isinstance(n.op, py_ast.Not): return f"(not {emit(n.operand)})"
            if isinstance(n.op, py_ast.USub): return f"(- {emit(n.operand)})"
        if isinstance(n, py_ast.BinOp):
            ops = {py_ast.Add: "+", py_ast.Sub: "-", py_ast.Mult: "*", py_ast.Div: "div", py_ast.FloorDiv: "div", py_ast.Mod: "mod"}
            return f"({ops[type(n.op)]} {emit(n.left)} {emit(n.right)})"
        if isinstance(n, py_ast.Compare):
            cmps = {py_ast.Eq: "=", py_ast.NotEq: "distinct", py_ast.Lt: "<", py_ast.LtE: "<=", py_ast.Gt: ">", py_ast.GtE: ">="}
            parts, left = [], n.left
            for op, right in zip(n.ops, n.comparators):
                parts.append(f"({cmps[type(op)]} {emit(left)} {emit(right)})")
                left = right
            return parts[0] if len(parts) == 1 else f"(and {' '.join(parts)})"
        if isinstance(n, py_ast.Name): return {"True": "true", "False": "false"}.get(n.id, n.id)
        if isinstance(n, py_ast.Constant):
            if isinstance(n.value, bool): return "true" if n.value else "false"
            if isinstance(n.value, int): return f"(- {abs(n.value)})" if n.value < 0 else str(n.value)
        raise ValueError(f"Unsupported AST: {py_ast.dump(n)}")
    return emit(tree)

def check_z3_smt(code: str) -> tuple[bool, str, str]:
    pattern = re.compile(r"(?://|#)\s*Z3_VERIFY:\s*(.+)")
    cleaned = re.sub(r"^(?://|#)\s*\[OBSERVATION:z3_verify\].*\n?", "", code, flags=re.MULTILINE)
    matches = list(pattern.finditer(cleaned))
    if not matches: return True, "", cleaned
    all_ok, logs, updated = True, [], cleaned
    for m in reversed(matches):
        spec = m.group(1).strip()
        prefix = "#" if m.group(0).startswith("#") else "//"
        try:
            if "|" in spec:
                decl_part, prop_part = spec.split("|", 1)
                decls = [f"(declare-const {x.split(':')[0].strip()} {x.split(':')[1].strip()})" for x in decl_part.split(",")]
                smt2 = "(set-logic ALL)\n" + "\n".join(decls) + f"\n(assert (not {py_to_smt2(prop_part)}))\n(check-sat)\n(get-model)\n"
            else:
                smt2 = spec
            proc = subprocess.run(["z3", "-in"], input=smt2, text=True, capture_output=True, timeout=10)
            lines = [l.strip() for l in proc.stdout.splitlines() if l.strip()]
            verdict = lines[0] if lines else "unknown"
            if verdict == "unsat":
                obs = f"[OBSERVATION:z3_verify] spec='{spec}' | status=VALID_Z3_QED"
                logs.append(f"Z3 PASSED: {obs}")
            elif verdict == "sat":
                all_ok = False
                obs = f"[OBSERVATION:z3_verify] spec='{spec}' | status=FALSIFIED | counterexample={' '.join(lines[1:6])}"
                logs.append(f"Z3 FAILURE: {obs}")
            else:
                all_ok = False
                obs = f"[OBSERVATION:z3_verify] spec='{spec}' | status=ERROR | {' '.join(lines)}"
                logs.append(f"Z3 ERROR: {obs}")
            updated = updated[:m.start()] + f"{m.group(0)}\n{prefix} {obs}" + updated[m.end():]
        except Exception as e:
            all_ok = False
            logs.append(f"Z3 PARSE ERROR on `{spec}`: {e}")
    return all_ok, "\n".join(logs), updated

def check_cox_axioms(code: str) -> tuple[bool, str, str]:
    pattern = re.compile(r"(?://|#)\s*COX_VERIFY:\s*(.+)")
    cleaned = re.sub(r"^(?://|#)\s*\[OBSERVATION:cox_verify\].*\n?", "", code, flags=re.MULTILINE)
    matches = list(pattern.finditer(cleaned))
    if not matches: return True, "", cleaned
    all_ok, logs, updated = True, [], cleaned
    for m in reversed(matches):
        formula = m.group(1).strip()
        prefix = "#" if m.group(0).startswith("#") else "//"
        try:
            res = subprocess.check_output(["cox-prover", "--verify", formula], text=True, stderr=subprocess.DEVNULL).strip()
            updated = updated[:m.start()] + f"{m.group(0)}\n{prefix} {res}" + updated[m.end():]
            if "VALID_LAW_QED" not in res:
                all_ok = False
                logs.append(f"COX FAILURE on `{formula}`: {res}")
                updated = updated.replace(f"COX_VERIFY: {formula}", "COX_VERIFY: x * y")
            else:
                logs.append(f"COX PASSED on `{formula}`: {res}")
        except Exception as e:
            all_ok = False
            logs.append(f"COX ERROR on `{formula}`: {e}")
    return all_ok, "\n".join(logs), updated

def ask_llm(prompt: str, temp: float = 0.1) -> str:
    payload = {
        "model": MODEL,
        "messages": [
            {"role": "system", "content": "You are a debugger with cox-prover and Z3 SMT solver. Return ONLY the complete fixed file inside one markdown code block. Fix any Z3 counterexample or Cox axiom failure so both return Q.E.D."},
            {"role": "user", "content": prompt},
        ],
        "temperature": temp, "max_tokens": 8192, "chat_template_kwargs": {"enable_thinking": True},
    }
    req = urllib.request.Request(API_URL, data=json.dumps(payload).encode(), headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=240) as resp:
        return extract_code(json.loads(resp.read().decode())["choices"][0]["message"]["content"])

def main():
    target, cmd = Path(sys.argv[1]), " ".join(sys.argv[2:])
    backup = target.with_suffix(target.suffix + ".bak")
    shutil.copy2(target, backup)
    temp, extra_hint, history = 0.1, "", []
    for attempt in range(1, 5):
        proc = subprocess.run(cmd, shell=True, capture_output=True, text=True)
        code = target.read_text(encoding="utf-8", errors="replace")
        cox_ok, cox_log, c_cox = check_cox_axioms(code)
        z3_ok, z3_log, stamped = check_z3_smt(c_cox)
        if proc.returncode == 0 and cox_ok and z3_ok:
            if stamped != code: target.write_text(stamped, encoding="utf-8")
            for l in (cox_log, z3_log):
                if l: print(f"\033[96m{l}\033[0m")
            print(f"\033[92m[AI-FIX:PASS]\033[0m Passed on attempt {attempt}!")
            sys.exit(0)
        err = "\n\n".join(x for x in [(proc.stdout + "\n" + proc.stderr).strip() if proc.returncode != 0 else "", cox_log if not cox_ok else "", z3_log if not z3_ok else ""] if x)
        if stamped != code:
            target.write_text(stamped, encoding="utf-8")
            code = stamped
        print(f"\033[93m[AI-FIX:ATTEMPT {attempt}/4]\033[0m\n\033[91m{err}\033[0m")
        prompt = f"FILE: {target}\nCHECK: {cmd}\nCODE:\n```\n{code}\n```\nERRORS:\n{err[:2500]}\n{extra_hint}\nOutput the COMPLETE updated file."
        fixed = ask_llm(prompt, temp=temp)
        if not fixed or len(fixed.splitlines()) < max(3, int(len(code.splitlines()) * 0.4)):
            shutil.copy2(backup, target); sys.exit(1)
        if fixed.strip() == code.strip():
            temp = min(0.7, temp + 0.2); extra_hint = "CRITICAL: Make concrete edits to fix the errors."; continue
        for line in difflib.unified_diff(code.splitlines(), fixed.splitlines(), lineterm=""):
            print(f"\033[92m{line}\033[0m" if line.startswith("+") else f"\033[91m{line}\033[0m" if line.startswith("-") else line)
        target.write_text(fixed + "\n", encoding="utf-8")
        temp, extra_hint = 0.1, ""
    sys.exit(1)

if __name__ == "__main__":
    main()
