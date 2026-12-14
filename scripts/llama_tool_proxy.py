import http.server
import json
import re
import urllib.request
import uuid

UPSTREAM = "http://127.0.0.1:9931"

def extract_tool(text):
    m = re.search(r'\{[\s\S]*"name"\s*:\s*"([^"]+)"[\s\S]*"arguments"\s*:\s*(\{[\s\S]*?\})\s*\}', text)
    if not m:
        return None
    try:
        args = json.loads(m.group(2))
        return m.group(1), json.dumps(args)
    except (json.JSONDecodeError, TypeError, ValueError):
        return None

class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        req = urllib.request.Request(UPSTREAM + self.path)
        with urllib.request.urlopen(req) as r:
            body = r.read()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        length = int(self.headers.get("Content-Length", 0))
        payload = json.loads(self.rfile.read(length))
        is_stream = payload.get("stream", False)
        payload["stream"] = False  # Fetch full response so tool JSON can be parsed cleanly
        req = urllib.request.Request(
            UPSTREAM + self.path,
            data=json.dumps(payload).encode(),
            headers={"Content-Type": "application/json"},
        )
        with urllib.request.urlopen(req, timeout=600) as r:
            data = json.loads(r.read())

        msg = data["choices"][0]["message"]
        content = msg.get("content") or ""
        parsed = extract_tool(content) if payload.get("tools") else None

        if parsed:
            name, args_str = parsed
            tc_id = f"call_{uuid.uuid4().hex[:8]}"
            if is_stream:
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()
                chunk = {
                    "id": data.get("id", "chatcmpl-1"),
                    "object": "chat.completion.chunk",
                    "created": data.get("created", 0),
                    "model": data.get("model", ""),
                    "choices": [{
                        "index": 0,
                        "delta": {
                            "role": "assistant",
                            "tool_calls": [{
                                "index": 0,
                                "id": tc_id,
                                "type": "function",
                                "function": {"name": name, "arguments": args_str}
                            }]
                        },
                        "finish_reason": "tool_calls"
                    }]
                }
                self.wfile.write(f"data: {json.dumps(chunk)}\n\n".encode())
                self.wfile.write(b"data: [DONE]\n\n")
                return
            else:
                msg["content"] = None
                msg["tool_calls"] = [{
                    "id": tc_id,
                    "type": "function",
                    "function": {"name": name, "arguments": args_str}
                }]
                data["choices"][0]["finish_reason"] = "tool_calls"

        if is_stream:
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.end_headers()
            chunk = {
                "id": data.get("id", "chatcmpl-1"),
                "object": "chat.completion.chunk",
                "created": data.get("created", 0),
                "model": data.get("model", ""),
                "choices": [{"index": 0, "delta": {"role": "assistant", "content": content}, "finish_reason": "stop"}]
            }
            self.wfile.write(f"data: {json.dumps(chunk)}\n\n".encode())
            self.wfile.write(b"data: [DONE]\n\n")
        else:
            out = json.dumps(data).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(out)

    def log_message(self, *args):
        pass

http.server.ThreadingHTTPServer(("127.0.0.1", 8080), Handler).serve_forever()
