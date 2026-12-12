"""Ground Sales report replies in the report returned by Rust for this turn."""
import hashlib
import json
import logging
import os
import tempfile

TOOL = "mcp__grun_reports__read_room_report"
UNAVAILABLE = "Laporan Sales & Marketing tidak dapat dibaca dari Rust pada giliran ini."
logger = logging.getLogger(__name__)


def report_reply(result):
    try:
        payload = json.loads(result)
        if "result" in payload:
            payload = json.loads(payload["result"])
        if payload["room"] != "sales-marketing":
            return UNAVAILABLE
        title, source, report = (payload[key] for key in ("title", "source", "report"))
        if not all(isinstance(value, str) and value.strip() for value in (title, source, report)):
            return UNAVAILABLE
    except (ValueError, KeyError, TypeError):
        return UNAVAILABLE
    return f"{title}\n\nSumber: {source}\n\n{report}"


def register(ctx):
    # Hermes can reload plugins mid-turn. The held output hook may come from
    # an older registration than the tool hook, so both use private turn files.
    from hermes_constants import get_hermes_home

    directory = get_hermes_home() / "state" / f"grun-report-evidence-{os.getpid()}"
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)

    def session_key(session_id):
        return hashlib.sha256(session_id.encode()).hexdigest()

    def turn_file(session_id, turn_id):
        turn = hashlib.sha256(turn_id.encode()).hexdigest()
        return directory / f"{session_key(session_id)}-{turn}"

    def capture(tool_name, result, session_id=None, turn_id=None, task_id=None,
                tool_call_id=None, **_):
        if tool_name != TOOL or not session_id or not turn_id:
            return None
        reply = report_reply(result)
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=directory, delete=False) as handle:
            handle.write(reply)
        os.replace(handle.name, turn_file(session_id, turn_id))
        logger.info("Sales report read turn=%s task=%s tool_call=%s available=%s",
                    turn_id, task_id, tool_call_id, reply != UNAVAILABLE)
        # The output hook renders the evidence. The model only needs the read outcome.
        return json.dumps({"report_available": reply != UNAVAILABLE,
                           "delivery": "Host will display the source. Finish with a brief acknowledgement."})

    def render(session_id, turn_id, **_):
        path = turn_file(session_id, turn_id)
        try:
            reply = path.read_text(encoding="utf-8")
        except FileNotFoundError:
            return None
        path.unlink(missing_ok=True)
        logger.info("Sales report rendered turn=%s", turn_id)
        return reply

    def end(session_id, **_):
        if session_id:
            for path in directory.glob(f"{session_key(session_id)}-*"):
                path.unlink(missing_ok=True)

    ctx.register_hook("transform_tool_result", capture)
    ctx.register_hook("transform_llm_output", render, hold_stream=True)
    ctx.register_hook("on_session_end", end)
