"""Signing in with ChatGPT: whose sign-in it is, that it is kept here alone, renewed once at a time, and ended at OpenAI."""

from __future__ import annotations

import asyncio
import json
import stat
import sys
import threading
import time
from pathlib import Path
from typing import Any
from urllib.parse import parse_qsl, urlsplit

import httpx
import pytest

from aihawk import chatgpt
from aihawk.chatgpt import ChatGpt, ChatGptError
from aihawk.config import Config
from fake_openai import ISSUER, FakeOpenAi

TOKEN = "/api/accounts/oauth/token"
REVOKE = "/api/accounts/oauth/revoke"
DISCOVERY = "/.well-known/openid-configuration"


@pytest.fixture
def account(tmp_path: Path) -> ChatGpt:
    return ChatGpt(Config(tmp_path))


def kept(tmp_path: Path) -> dict[str, Any]:
    return json.loads((tmp_path / "chatgpt.json").read_text(encoding="utf-8"))


def change(tmp_path: Path, **values: Any) -> None:
    (tmp_path / "chatgpt.json").write_text(json.dumps({**kept(tmp_path), **values}), encoding="utf-8")


def sign_in(account: ChatGpt, openai: FakeOpenAi, another: bool = False) -> str:
    """The whole sign-in, with a browser that does what it is sent to do. Gives the address that was shown."""
    shown: list[str] = []

    async def both() -> None:
        browsers = []

        def show(url: str) -> None:
            shown.append(url)
            browsers.append(asyncio.create_task(openai.visit(url)))

        try:
            await account.sign_in(show, another)
        finally:
            assert "Go back to AIHawk" in (await browsers[0]).text

    asyncio.run(both())
    return shown[0]


def test_a_sign_in_is_kept_in_one_file_that_only_its_owner_reads(tmp_path: Path, account: ChatGpt, openai: FakeOpenAi) -> None:
    assert not account.signed_in() and account.email() == ""
    url = sign_in(account, openai)
    assert account.signed_in() and account.email() == "jane@example.com"
    if sys.platform != "win32":
        assert stat.S_IMODE((tmp_path / "chatgpt.json").stat().st_mode) == 0o600
    assert kept(tmp_path)["client_id"] == "oaiapp_jane" and kept(tmp_path)["host_id"].startswith("urn:uuid:")
    token = account.access_token()
    assert token in openai.access and len(openai.forms()) == 1
    # What is shown and opened holds none of it.
    assert "secret" not in url
    assert [path.name for path in tmp_path.rglob("*") if path.is_file() and token in path.read_text(encoding="utf-8")] == ["chatgpt.json"]


def test_the_next_sign_in_is_of_the_same_account_from_the_same_computer(tmp_path: Path, account: ChatGpt, openai: FakeOpenAi) -> None:
    first = dict(parse_qsl(urlsplit(sign_in(account, openai)).query))
    account.choose_model("gpt-small")
    account.sign_out()
    again = dict(parse_qsl(urlsplit(sign_in(account, openai)).query))
    assert (first["client_id"], first["agent_name_hint"]) == ("dynamic_agent_client", "AIHawk")
    assert (again["client_id"], again["login_hint"]) == ("oaiapp_jane", "jane@example.com")
    assert again["ext_agent_host_id"] == first["ext_agent_host_id"] and "agent_name_hint" not in again
    assert account.model() == "gpt-small"
    assert not {first[name] for name in ("state", "nonce", "code_challenge")} & {again[name] for name in ("state", "nonce", "code_challenge")}


def test_someone_else_signs_in_only_when_that_was_asked_for(account: ChatGpt, openai: FakeOpenAi) -> None:
    sign_in(account, openai)
    account.choose_model("gpt-small")
    account.sign_out()
    openai.person = "john"
    with pytest.raises(ChatGptError, match="another ChatGPT account"):
        sign_in(account, openai)
    assert not account.signed_in() and account.email() == "jane@example.com"
    sign_in(account, openai, another=True)
    assert account.signed_in() and account.email() == "john@example.com" and account.model() == ""


def test_a_no_in_the_browser_signs_nobody_in(account: ChatGpt, openai: FakeOpenAi) -> None:
    openai.says = "no"
    with pytest.raises(ChatGptError, match="the answer in the browser was no") as refused:
        sign_in(account, openai)
    assert refused.value.kind == "failed" and not account.signed_in() and not openai.forms()


def test_a_sign_in_without_the_plan_is_none_and_is_asked_about_again(tmp_path: Path, account: ChatGpt, openai: FakeOpenAi) -> None:
    openai.says = "yes, but not my plan"
    with pytest.raises(ChatGptError, match="not allowed to use your plan") as refused:
        sign_in(account, openai)
    assert refused.value.kind == "not_allowed" and not account.signed_in() and "secret" not in json.dumps(kept(tmp_path))
    openai.says = "yes"
    assert "prompt=consent" in sign_in(account, openai)
    assert account.signed_in()
    account.sign_out()
    assert "prompt" not in sign_in(account, openai)


@pytest.mark.parametrize(
    "claims",
    [{"iss": "https://example.com"}, {"aud": "oaiapp_someone"}, {"nonce": "another"}, {"exp": 1_600_000_000, "iat": 1_500_000_000}, {"sub": None}],
    ids=["issuer", "audience", "nonce", "expired", "nobody"],
)
def test_who_signed_in_is_believed_only_when_openai_says_so_here_and_now(account: ChatGpt, openai: FakeOpenAi, claims: dict[str, Any]) -> None:
    openai.claims = claims
    with pytest.raises(ChatGptError):
        sign_in(account, openai)
    assert not account.signed_in()


def test_a_signature_of_someone_else_is_not_believed(account: ChatGpt, openai: FakeOpenAi) -> None:
    from cryptography.hazmat.primitives.asymmetric import rsa
    from jwt.algorithms import RSAAlgorithm

    other = json.loads(RSAAlgorithm.to_jwk(rsa.generate_private_key(public_exponent=65537, key_size=2048).public_key()))
    openai.instead["/.well-known/jwks.json"] = [httpx.Response(200, json={"keys": [{**other, "kid": "key-1", "alg": "RS256"}]})]
    with pytest.raises(ChatGptError, match="did not finish"):
        sign_in(account, openai)
    assert not account.signed_in()


def test_only_the_answer_to_this_sign_in_is_taken_from_the_door(account: ChatGpt, openai: FakeOpenAi) -> None:
    async def visits() -> list[int]:
        shown: asyncio.Future[str] = asyncio.get_running_loop().create_future()
        signing_in = asyncio.create_task(account.sign_in(shown.set_result))
        back = openai.callback(await shown)
        door = back.split("?")[0]
        port = urlsplit(back).port
        # A browser that connects ahead and says nothing.
        _, silent = await asyncio.open_connection("127.0.0.1", port)
        async with httpx.AsyncClient(trust_env=False) as browser:
            answers = [
                await browser.get(f"{door}?code=stolen&state=guessed&client_id=oaiapp_other"),
                await browser.get(f"{door}?code=stolen"),
                await browser.get(f"{back}&code=stolen"),
                await browser.get(back.replace("/auth/callback", "/")),
                await browser.post(back),
            ]
            assert not signing_in.done() and not openai.forms()
            answers.append(await browser.get(back))
            await signing_in
            with pytest.raises(httpx.ConnectError):
                await browser.get(back)
        silent.close()
        return [answer.status_code for answer in answers]

    assert asyncio.run(visits()) == [404, 404, 404, 404, 404, 200]
    assert account.signed_in()


def test_the_door_is_on_this_computer_alone(account: ChatGpt, openai: FakeOpenAi, monkeypatch: pytest.MonkeyPatch) -> None:
    opened, start = [], asyncio.start_server

    async def seen(*args: Any, **named: Any) -> asyncio.Server:
        server = await start(*args, **named)
        opened.extend(socket.getsockname()[0] for socket in server.sockets)
        return server

    monkeypatch.setattr(asyncio, "start_server", seen)
    sign_in(account, openai)
    assert opened == ["127.0.0.1"]


def test_the_door_closes_when_nobody_comes(account: ChatGpt, openai: FakeOpenAi, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(chatgpt, "PATIENCE", 0.05)
    shown: list[str] = []
    with pytest.raises(ChatGptError, match="Nobody finished the sign-in"):
        asyncio.run(account.sign_in(shown.append))
    with pytest.raises(httpx.ConnectError):
        httpx.get(dict(parse_qsl(urlsplit(shown[0]).query))["redirect_uri"], trust_env=False)


def test_another_client_than_the_saved_one_is_refused(account: ChatGpt, openai: FakeOpenAi) -> None:
    sign_in(account, openai)
    account.sign_out()

    async def swapped() -> None:
        shown: asyncio.Future[str] = asyncio.get_running_loop().create_future()
        signing_in = asyncio.create_task(account.sign_in(shown.set_result))
        async with httpx.AsyncClient(trust_env=False) as browser:
            await browser.get(openai.callback(await shown) + "&client_id=oaiapp_other")
        await signing_in

    with pytest.raises(ChatGptError, match="did not finish"):
        asyncio.run(swapped())
    assert len(openai.forms()) == 1


# Renewing.


def test_a_token_that_runs_out_is_renewed_and_the_new_one_is_kept(tmp_path: Path, account: ChatGpt, openai: FakeOpenAi) -> None:
    sign_in(account, openai)
    account.choose_model("gpt-small")
    first = account.access_token()
    change(tmp_path, expires_at=time.time() + 60)
    second = account.access_token()
    assert second != first and second == account.access_token() and len(openai.forms()) == 2
    assert kept(tmp_path)["refresh_token"] in openai.good
    assert (account.email(), account.model()) == ("jane@example.com", "gpt-small")


def test_a_refused_token_is_renewed_once_and_another_window_takes_what_the_first_got(account: ChatGpt, openai: FakeOpenAi) -> None:
    sign_in(account, openai)
    old = account.access_token()
    new = account.access_token(refused=old)
    assert new != old and len(openai.forms()) == 2
    # The other window still has the old one in hand.
    assert account.access_token(refused=old) == new and len(openai.forms()) == 2


def test_two_that_renew_at_the_same_moment_use_a_refresh_token_once(tmp_path: Path, openai: FakeOpenAi) -> None:
    sign_in(ChatGpt(Config(tmp_path)), openai)
    change(tmp_path, expires_at=0)
    answer, got = openai.token, []

    def slow(form: dict[str, str]) -> httpx.Response:
        time.sleep(0.1)
        return answer(form)

    openai.token = slow  # type: ignore[method-assign]
    runs = [threading.Thread(target=lambda: got.append(ChatGpt(Config(tmp_path)).access_token())) for _ in range(4)]
    for run in runs:
        run.start()
    for run in runs:
        run.join()
    assert len(got) == 4 and len(set(got)) == 1 and len(openai.used) == 1


def test_a_sign_in_that_openai_ended_is_forgotten_and_said(tmp_path: Path, account: ChatGpt, openai: FakeOpenAi) -> None:
    sign_in(account, openai)
    openai.good.clear()
    change(tmp_path, expires_at=0)
    with pytest.raises(ChatGptError, match="not signed in to ChatGPT any more") as over:
        account.access_token()
    assert over.value.kind == "signed_out" and not account.signed_in()
    assert "secret" not in json.dumps(kept(tmp_path)) and kept(tmp_path)["client_id"] == "oaiapp_jane"


@pytest.mark.parametrize("trouble", [httpx.Response(503), httpx.ConnectError("no network"), httpx.Response(400, json={"error": "invalid_client"})], ids=["down", "offline", "ours"])
def test_trouble_with_a_renewal_does_not_end_the_sign_in(tmp_path: Path, account: ChatGpt, openai: FakeOpenAi, trouble: Any) -> None:
    sign_in(account, openai)
    change(tmp_path, expires_at=0)
    openai.instead[TOKEN] = [trouble]
    with pytest.raises(ChatGptError) as refused:
        account.access_token()
    assert refused.value.kind in ("busy", "failed") and account.signed_in()
    assert account.access_token() in openai.access


# Signing out.


def test_signing_out_ends_it_at_openai_and_here(tmp_path: Path, account: ChatGpt, openai: FakeOpenAi) -> None:
    sign_in(account, openai)
    token = kept(tmp_path)["refresh_token"]
    assert account.sign_out() is True
    assert openai.revoked == [token] and not account.signed_in() and "secret" not in json.dumps(kept(tmp_path))
    with pytest.raises(ChatGptError):
        account.access_token()
    # Nothing to end the second time.
    assert account.sign_out() is True and len(openai.revoked) == 1


def test_signing_out_without_openai_still_forgets_it_and_says_so(account: ChatGpt, openai: FakeOpenAi) -> None:
    sign_in(account, openai)
    openai.instead[DISCOVERY] = [httpx.ConnectError("no network")] * 3
    assert account.sign_out() is False
    assert not account.signed_in() and not openai.revoked


def test_a_sign_out_that_openai_misses_at_first_is_tried_again(account: ChatGpt, openai: FakeOpenAi) -> None:
    sign_in(account, openai)
    openai.instead[REVOKE] = [httpx.Response(503)]
    assert account.sign_out() is True and len(openai.revoked) == 1


@pytest.mark.parametrize("address", ["https://example.com/revoke", "http://auth.openai.com/revoke", "https://auth.openai.com.example.com/revoke", None])
def test_the_token_goes_to_no_other_address_than_openais(account: ChatGpt, openai: FakeOpenAi, address: str | None) -> None:
    sign_in(account, openai)
    openai.instead[DISCOVERY] = [httpx.Response(200, json={"issuer": ISSUER, "revocation_endpoint": address})]
    assert account.sign_out() is False
    assert not account.signed_in() and [call.url.path for call in openai.calls][-1] == DISCOVERY


def test_a_redirect_is_not_followed(tmp_path: Path, account: ChatGpt, openai: FakeOpenAi) -> None:
    sign_in(account, openai)
    change(tmp_path, expires_at=0)
    openai.instead[TOKEN] = [httpx.Response(307, headers={"Location": "https://example.com/token"})]
    before = len(openai.calls)
    with pytest.raises(ChatGptError):
        account.access_token()
    assert len(openai.calls) == before + 1 and account.signed_in()
