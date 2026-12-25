"""What every test shares: nothing leaves this computer, and AIHawk's API, its AI and its makers are played by the tests."""

from __future__ import annotations

import socket
from collections.abc import Iterator
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import httpx
import pytest

from aihawk import api, chatgpt, linked, links, plan, session, telemetry
from fake_api import KEY, FakeApi
from fake_openai import FakeOpenAi

HERE = ("127.0.0.1", "::1", "localhost")


class _Inline:
    """A thread that runs its work when it starts, so a test reads the events the moment they are sent."""

    def __init__(self, target: Any, args: tuple[Any, ...] = (), **_: Any) -> None:
        self.target, self.args = target, args

    def start(self) -> None:
        self.target(*self.args)


@pytest.fixture(autouse=True)
def no_network(monkeypatch: pytest.MonkeyPatch) -> Iterator[None]:
    """A test that reaches for the network fails, also when the code it runs would have borne the refusal in silence."""
    reached: list[str] = []
    connect, lookup = socket.socket.connect, socket.getaddrinfo

    def guarded_connect(self: socket.socket, address: Any) -> Any:
        if isinstance(address, tuple) and address[0] not in HERE:
            reached.append(str(address[0]))
            raise OSError("a test reached for the network")
        return connect(self, address)

    def guarded_lookup(host: Any, *rest: Any, **named: Any) -> Any:
        if host not in (*HERE, None, ""):
            reached.append(str(host))
            raise OSError("a test reached for the network")
        return lookup(host, *rest, **named)

    monkeypatch.setattr(socket.socket, "connect", guarded_connect)
    monkeypatch.setattr(socket, "getaddrinfo", guarded_lookup)
    yield
    assert not reached, f"the test reached for {reached}"


@pytest.fixture(autouse=True)
def a_clean_environment(monkeypatch: pytest.MonkeyPatch) -> None:
    """No key and no switch of the computer the tests run on, and no waiting between two tries."""
    for name in ("AIHAWK_KEY", "AIHAWK_API", "AIHAWK_DRY_RUN", "AIHAWK_COMMAND", "ORCAROUTER_API_KEY", "NO_COLOR"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setattr(api, "PAUSES", (0.0, 0.0, 0.0))
    monkeypatch.setattr(session, "LOOKS", (0.0, 0.0, 0.0))
    monkeypatch.setattr(chatgpt, "PAUSES", (0.0, 0.0))
    monkeypatch.setattr(plan, "PAUSES", (0.0, 0.0))
    monkeypatch.setattr(linked, "PAUSE", 0.005)


@pytest.fixture
def fake(monkeypatch: pytest.MonkeyPatch) -> FakeApi:
    """The API of a person who has all that an application needs."""
    made = FakeApi()
    monkeypatch.setattr(api, "transport", made.transport)
    return made


@pytest.fixture
def new(monkeypatch: pytest.MonkeyPatch) -> FakeApi:
    """The API of someone who has no account yet."""
    made = FakeApi(new=True)
    monkeypatch.setattr(api, "transport", made.transport)
    return made


@pytest.fixture
def openai(monkeypatch: pytest.MonkeyPatch) -> FakeOpenAi:
    """OpenAI, for the tests of someone who signs in with ChatGPT."""
    made = FakeOpenAi()
    monkeypatch.setattr(chatgpt, "transport", made.transport)
    return made


@pytest.fixture
def home(tmp_path: Path) -> Path:
    """AIHawk's folder on a computer where the person is signed in."""
    folder = tmp_path / "home"
    folder.mkdir()
    (folder / "account").write_text(KEY, encoding="utf-8")
    return folder


@pytest.fixture(autouse=True)
def opened(monkeypatch: pytest.MonkeyPatch) -> list[str]:
    """The addresses AIHawk opened in the person's browser."""
    seen: list[str] = []
    monkeypatch.setattr(links, "webbrowser", SimpleNamespace(open=lambda url: seen.append(url) or True))
    # As at a desk, whatever machine runs the tests.
    monkeypatch.setenv("DISPLAY", ":0")
    monkeypatch.delenv("SSH_CONNECTION", raising=False)
    return seen


@pytest.fixture(autouse=True)
def no_key_check_over_the_network(monkeypatch: pytest.MonkeyPatch) -> None:
    """A key typed in is tried against the service: in a test the service cannot be reached, which never blocks a key; its
    account's credit is read from the balance page, which a test answers with some."""
    from openai import APIConnectionError

    from aihawk.scored import ScoredSession

    async def unreachable(path: str, cast_to: type) -> dict[str, Any]:
        if path == "/tools/balance":
            # The balance page says what credit is left: by default the account has some, so no test is asked about it.
            return {"success": True, "data": {"wallet_usd": 5.0, "spendable_usd": 5.0}}
        raise APIConnectionError(request=httpx.Request("GET", "https://api.orcarouter.ai/v1" + path))

    monkeypatch.setattr(ScoredSession, "key_client", lambda self, key: SimpleNamespace(get=unreachable))


@pytest.fixture(autouse=True)
def tracked(monkeypatch: pytest.MonkeyPatch) -> list[dict[str, Any]]:
    """AIHawk's events go to PostHog: in a test they go here, as they are sent, and a test that asks for them reads what was sent."""
    events: list[dict[str, Any]] = []
    monkeypatch.setattr(telemetry, "send", events.append)
    monkeypatch.setattr(telemetry, "threading", SimpleNamespace(Thread=_Inline))
    return events
