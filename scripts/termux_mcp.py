import json
import subprocess
import sys


def run_cmd(cmd, stdin_text=None):
    try:
        res = subprocess.run(cmd, check=False, input=stdin_text, text=True, capture_output=True, timeout=15)
        return res.stdout.strip() or res.stderr.strip() or "OK"
    except (subprocess.SubprocessError, OSError) as e:
        return f"Error: {e}"

TOOLS = [
    {
        "name": "phone_battery",
        "description": "Get current Android battery percentage, charging status, and temperature.",
        "inputSchema": {"type": "object", "properties": {}}
    },
    {
        "name": "phone_notify",
        "description": "Send a native Android push notification to the phone.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "title": {"type": "string"},
                "content": {"type": "string"}
            },
            "required": ["title", "content"]
        }
    },
    {
        "name": "phone_clipboard",
        "description": "Read or write the Android system clipboard.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "action": {"type": "string", "enum": ["get", "set"]},
                "text": {"type": "string", "description": "Text to copy when action is set"}
            },
            "required": ["action"]
        }
    },
    {
        "name": "phone_sms_list",
        "description": "Read recent SMS messages on the phone.",
        "inputSchema": {
            "type": "object",
            "properties": {"limit": {"type": "integer", "default": 5}}
        }
    },
    {
        "name": "phone_sensors",
        "description": "List available hardware sensors or read current sensor values.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "sensor": {"type": "string", "description": "Sensor name (leave empty to list available sensors)"}
            }
        }
    }
]

def handle_call(name, args):
    if name == "phone_battery":
        return run_cmd(["termux-battery-status"])
    elif name == "phone_notify":
        return run_cmd(["termux-notification", "-t", args["title"], "-c", args["content"]])
    elif name == "phone_clipboard":
        if args["action"] == "get":
            return run_cmd(["termux-clipboard-get"])
        return run_cmd(["termux-clipboard-set"], stdin_text=args.get("text", ""))
    elif name == "phone_sms_list":
        limit = str(args.get("limit", 5))
        return run_cmd(["termux-sms-list", "-l", limit])
    elif name == "phone_sensors":
        sensor = args.get("sensor", "").strip()
        if not sensor:
            return run_cmd(["termux-sensor", "-l"])
        return run_cmd(["termux-sensor", "-s", sensor, "-n", "1"])
    return f"Unknown tool: {name}"

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    msg = json.loads(line)
    req_id = msg.get("id")
    method = msg.get("method")
    if method == "initialize":
        resp = {
            "jsonrpc": "2.0", "id": req_id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "termux-hardware", "version": "1.0.0"}
            }
        }
    elif method == "tools/list":
        resp = {"jsonrpc": "2.0", "id": req_id, "result": {"tools": TOOLS}}
    elif method == "tools/call":
        params = msg.get("params", {})
        out = handle_call(params.get("name"), params.get("arguments", {}))
        resp = {
            "jsonrpc": "2.0", "id": req_id,
            "result": {"content": [{"type": "text", "text": out}]}
        }
    elif req_id is not None:
        resp = {"jsonrpc": "2.0", "id": req_id, "result": {}}
    else:
        continue
    sys.stdout.write(json.dumps(resp) + "\n")
    sys.stdout.flush()
