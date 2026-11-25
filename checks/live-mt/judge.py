"""Judge a live-model self-test run (issues #10 and #12).

    python judge.py <self-test folder> <proxy log.jsonl>

- With the card, the request carried the speaker's card as character
  context, and the model answered.
- Without the card, no character context was sent, and the model answered.
- The voice check's prompt carried the card and both lines as inert
  reference data. The model's real reply was classified as the window showed
  it, by the rule the app uses (the first of "in voice" and "off voice" wins;
  neither is "unclear").
- No step changed a line (the self-test steps check that themselves).
"""
import json
import sys
from pathlib import Path


def verdict(reply: str) -> str:
    lowered = reply.lower()
    found = {}
    for label, words in (("In voice", ("in voice", "in_voice")), ("Off voice", ("off voice", "off_voice", "out of character"))):
        hits = [lowered.find(word) for word in words if word in lowered]
        if hits:
            found[label] = min(hits)
    if not found:
        return "Unclear"
    return min(found, key=found.get)


def main():
    folder, log = Path(sys.argv[1]), Path(sys.argv[2])
    shown = json.loads((folder / "live-results.json").read_text(encoding="utf-8"))
    exchanges = [json.loads(line) for line in log.read_text(encoding="utf-8").splitlines() if line.strip()]
    chats = [e for e in exchanges if e["path"].endswith("/chat/completions")]
    voices = [e for e in exchanges if e["path"].endswith("/api/generate")]
    problems = []

    def user_message(exchange):
        return "\n".join(m.get("content", "") for m in exchange["sent"].get("messages", []) if m.get("role") == "user")

    if len(chats) < 2:
        problems.append(f"{len(chats)} MT requests reached the model, expected 2")
    else:
        with_card, without_card = chats[-2], chats[-1]
        for name, exchange, wanted in (("with the card", with_card, True), ("without the card", without_card, False)):
            body = user_message(exchange)
            has = "character_context" in body
            print(f"MT {name}: character_context sent: {has}; reply: {exchange.get('reply', exchange.get('error'))!r}")
            if has != wanted:
                problems.append(f"MT {name}: character_context sent is {has}")
            if "reply" not in exchange:
                problems.append(f"MT {name}: no reply ({exchange.get('error')})")
        print(f"  window, with the card: {shown.get('draft_with_card', {}).get('titles')}")
        print(f"  window, without: {shown.get('draft_without_card', {}).get('titles')}")

    if not voices:
        problems.append("no voice check reached the model")
    else:
        exchange = voices[-1]
        prompt = exchange["sent"].get("prompt", "")
        for block in ("<character_voice>", "<voice_source>", "<voice_target>"):
            if block not in prompt:
                problems.append(f"the voice check prompt has no {block}")
        reply = exchange.get("reply", "")
        expected = verdict(reply)
        titles = shown.get("voice_check", {}).get("titles", [])
        print(f"voice check: the model said {reply!r}")
        print(f"  the rule reads it as {expected!r}; the window showed {titles[:1]}")
        if not titles or not titles[0].startswith(expected):
            problems.append(f"the window showed {titles[:1]}, the reply reads as {expected!r}")

    print("\n" + ("live check passed" if not problems else "live check FAILED:\n  " + "\n  ".join(problems)))
    sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
