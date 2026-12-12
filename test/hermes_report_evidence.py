"""Replay the observed ungrounded reply against the Rust sales fixture."""
import json
from pathlib import Path
import runpy
import sys
import tempfile
from types import SimpleNamespace

plugin = runpy.run_path(str(Path("hermes/plugins/grun-report-evidence/__init__.py")))
fixture = json.load(sys.stdin)
hooks = {}


class Hooks:
    def register_hook(self, name, callback, **options):
        hooks[name] = callback, options


def check():
    plugin["register"](Hooks())
    render, options = hooks["transform_llm_output"]
    # The finalizer holds its original hook even if Hermes reloads the plugin.
    reloaded = runpy.run_path(str(Path("hermes/plugins/grun-report-evidence/__init__.py")))
    reloaded["register"](Hooks())
    capture = hooks["transform_tool_result"][0]
    assert options["hold_stream"]
    model_reply = fixture["report"] + "\nTayangan organik: 20/20 cocok."
    assert "20/20" in model_reply and "20/20" not in fixture["report"]
    kwargs = {"session_id": "fixture", "turn_id": "first"}
    raw = json.dumps({"result": json.dumps(fixture)})
    assert json.loads(capture(plugin["TOOL"], raw, **kwargs))["report_available"]
    assert render(response_text=model_reply, session_id="fixture", turn_id="second") is None
    answer = render(response_text=model_reply, **kwargs)
    assert answer.endswith(fixture["report"]) and fixture["source"] in answer
    assert "20/20" not in answer
    assert render(response_text=model_reply, **kwargs) is None
    capture(plugin["TOOL"], '{"error":"unavailable"}', **kwargs)
    assert render(response_text=model_reply, **kwargs) == plugin["UNAVAILABLE"]
    capture(plugin["TOOL"], raw, **kwargs)
    hooks["on_session_end"][0]("fixture")
    assert render(response_text=model_reply, **kwargs) is None


with tempfile.TemporaryDirectory() as home:
    sys.modules["hermes_constants"] = SimpleNamespace(get_hermes_home=lambda: Path(home))
    check()
