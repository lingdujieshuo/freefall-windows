"""LocModel (locmodel.com): llama.cpp on this computer, OpenAI-compatible."""

import httpx

from freefall.config import Config
from freefall.providers import get_provider, openai_compatible
from freefall.safety import egress


class Answer:
    def __init__(self, body, status=200):
        self.body, self.status_code = body, status

    def raise_for_status(self):
        if self.status_code != 200:
            raise httpx.HTTPError("x")

    def json(self):
        return self.body


def test_locmodel_local_uses_the_model_it_runs(monkeypatch):
    asked = []

    def get(url, **kw):
        asked.append((url, kw.get("trust_env")))
        return Answer({"data": [{"id": "C:\\AI-Models\\x\\Qwen3.6-27B-Q4_K_M.gguf"}]})

    monkeypatch.setattr(openai_compatible.httpx, "get", get)
    p = get_provider("locmodel:local", Config())
    assert asked == [("http://127.0.0.1:8686/v1/models", False)]
    assert p.model.endswith("Qwen3.6-27B-Q4_K_M.gguf")
    assert p.coordinate_space == "norm1000", "Qwen3.6 named by a Windows path"
    assert p.local_think_off and not p.think_off
    assert p.payload([], [], 10)["chat_template_kwargs"] == {"enable_thinking": False}


def test_a_named_model_is_kept_and_a_silent_server_falls_back(monkeypatch):
    def boom(url, **kw):
        raise httpx.ConnectError("down")

    monkeypatch.setattr(openai_compatible.httpx, "get", boom)
    assert get_provider("locmodel:local", Config()).model == "local"
    assert get_provider("locmodel:gemma-4", Config()).model == "gemma-4"


def test_running_model_never_asks_a_remote_server(monkeypatch):
    monkeypatch.setattr(openai_compatible.httpx, "get", lambda *a, **k: (_ for _ in ()).throw(AssertionError))
    assert openai_compatible.running_model("https://api.example.com/v1") == ""


def test_locmodel_counts_as_self_hosted():
    assert "locmodel" in egress.SELF_HOSTED
