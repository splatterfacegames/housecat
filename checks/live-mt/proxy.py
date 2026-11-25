"""A logging proxy between the desktop app and a live model (issues #10, #12).

    OPENROUTER_API_KEY=... python proxy.py <port> <log.jsonl> <model> <token>

It listens on 127.0.0.1 only, and answers only paths under /<token>, a
random value the run passes to the app in its endpoint, so another local
process cannot spend the key.

- POST /chat/completions (the OpenAI-compatible provider) is forwarded to
  OpenRouter as it is, with the model set to <model> when the app sent the
  provider's default.
- POST /api/generate (Ollama's API, which the voice check speaks) is turned
  into one OpenRouter chat request with its system and prompt, and the reply
  comes back in Ollama's shape, so a real model answers the voice check.

The key comes from the environment and is added here: the app never holds
it, and it is never logged. Each exchange is one JSON line in the log, with
the body the app sent and the model's reply.
"""
import json
import os
import sys
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

UPSTREAM = "https://openrouter.ai/api/v1/chat/completions"
PORT, LOG, MODEL, TOKEN = int(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4]
KEY = os.environ["OPENROUTER_API_KEY"]


def upstream(payload):
    request = urllib.request.Request(
        UPSTREAM,
        data=json.dumps(payload).encode("utf-8"),
        headers={"Authorization": f"Bearer {KEY}", "Content-Type": "application/json"},
    )
    with urllib.request.urlopen(request, timeout=120) as response:
        return json.loads(response.read().decode("utf-8"))


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        if not self.path.startswith(f"/{TOKEN}/"):
            self.send_error(403)
            return
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))).decode("utf-8"))
        entry = {"path": self.path, "sent": body}
        try:
            if self.path.endswith("/chat/completions"):
                payload = dict(body)
                if not payload.get("model") or payload["model"].startswith("gpt-"):
                    payload["model"] = MODEL
                answer = upstream(payload)
                entry["reply"] = answer["choices"][0]["message"]["content"]
            elif self.path.endswith("/api/generate"):
                messages = []
                if body.get("system"):
                    messages.append({"role": "system", "content": body["system"]})
                messages.append({"role": "user", "content": body["prompt"]})
                options = body.get("options") or {}
                reply = upstream({
                    "model": MODEL,
                    "messages": messages,
                    "temperature": options.get("temperature", 0.2),
                    "max_tokens": options.get("num_predict", 400),
                })["choices"][0]["message"]["content"]
                entry["reply"] = reply
                answer = {"model": body.get("model"), "response": reply, "done": True}
            else:
                self.send_error(404)
                return
            data = json.dumps(answer).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
        except Exception as error:  # the app sees a failure; the log says why
            entry["error"] = str(error)[:400]
            self.send_error(502)
        with open(LOG, "a", encoding="utf-8") as log:
            log.write(json.dumps(entry, ensure_ascii=False) + "\n")


ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
