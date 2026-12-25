"""The person's ChatGPT sign-in on this computer, as OpenAI describes it for open source programs that run where the person is:
https://developers.openai.com/siwc/token-sharing-open-source. It is kept in one file here and goes to OpenAI and to nobody else: it is in
no message, log or event, and AIHawk's own servers never see it."""

from __future__ import annotations

import asyncio
import base64
import hashlib
import json
import os
import secrets
import time
import uuid
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from typing import Any, Literal
from urllib.parse import parse_qsl, quote, urlencode, urlsplit

import httpx

from aihawk.config import Config, save_private
from aihawk.locks import Busy, locked

ISSUER = "https://auth.openai.com"
AUTHORIZE = f"{ISSUER}/api/accounts/authorize"
TOKEN = f"{ISSUER}/api/accounts/oauth/token"
SIGNING_KEYS = f"{ISSUER}/.well-known/jwks.json"
DISCOVERY = f"{ISSUER}/.well-known/openid-configuration"
RESOURCE = "https://api.openai.com/v1"
# Where the person sees what was used, and sets how much AIHawk may use.
USAGE_URL = "https://chatgpt.com/settings/usage"
# What a program calls itself before the person made it a client of their own, whose name comes back with the answer.
NEW_CLIENT = "dynamic_agent_client"
CALLBACK = "/auth/callback"
PLAN_SCOPE = "chatgpt.tokens.use.direct"
SCOPES = f"openid profile email offline_access resource.invoke {PLAN_SCOPE}"
# How long AIHawk listens for the browser to come back, in seconds, and how long before its end a token is renewed.
PATIENCE = 300.0
MARGIN = 120.0
# Between two tries to end a sign-in at OpenAI.
PAUSES = (0.5, 2.0)
# What OpenAI answers a renewal with once the sign-in is over.
OVER = {"invalid_grant", "invalid_refresh_token", "token_expired", "refresh_token_expired", "refresh_token_invalidated", "refresh_token_reused"}

SIGNED_OUT = "This computer is not signed in to ChatGPT any more."
UNREACHABLE = "Cannot reach ChatGPT. Check your internet connection and try again."
TROUBLE = "ChatGPT has a problem on its side. Try again in a few minutes."
NOT_FINISHED = "ChatGPT did not finish the sign-in. Try again."
TOO_SLOW = "Nobody finished the sign-in in the browser. Try again."
SAID_NO = "ChatGPT was not connected, because the answer in the browser was no."
NO_PLAN = "You are signed in to ChatGPT, but AIHawk was not allowed to use your plan. Try again, and allow it there."
OTHER_ACCOUNT = "That is another ChatGPT account than before. Try again, and choose to continue with another account."
CLOCK = "The clock of this computer is wrong, so the sign-in cannot be checked. Set the clock and try again."
PAGE = (
    '<!doctype html><html lang="en"><meta charset="utf-8"><title>AIHawk</title>'
    '<body style="font: 18px system-ui; max-width: 32rem; margin: 20vh auto; padding: 0 1rem"><p>{}</p>'
)

Kind = Literal["signed_out", "limit", "not_allowed", "busy", "failed"]


class ChatGptError(Exception):
    """ChatGPT did not do what was asked. `message` is written for the person, and `kind` is for the program: the sign-in is over
    (signed_out), the plan is used up for now (limit), OpenAI does not let this person use their plan here (not_allowed), the same
    may work in a moment (busy), or it will not (failed)."""

    def __init__(self, kind: Kind, message: str) -> None:
        super().__init__(message)
        self.kind = kind
        self.message = message


class _Refused(Exception):
    """OpenAI's sign-in said no, with this code."""


def transport() -> Any:
    """What carries the calls to OpenAI: the network. A test puts a scripted OpenAI here."""
    return None


def ssh_words(url: str) -> str:
    """Over SSH the browser is on another computer, and comes back to a port there: how to bring that port here. Empty at a desk."""
    if not os.environ.get("SSH_CONNECTION"):
        return ""
    port = urlsplit(dict(parse_qsl(urlsplit(url).query))["redirect_uri"]).port
    return f"You are here over SSH. First run this where your browser is, with the name of this computer: ssh -L {port}:127.0.0.1:{port} NAME"


def code_in(body: Any) -> str:
    """The code of a refusal, which OpenAI writes as {"error": "code"} in one place and as {"error": {"code": "code"}} in another."""
    error = body.get("error") if isinstance(body, dict) else None
    code = error.get("code") if isinstance(error, dict) else error
    return code if isinstance(code, str) else ""


def _call(method: str, url: str, **request: Any) -> dict[str, Any]:
    """One call to OpenAI's sign-in, and its answer. A redirect is not followed: what is sent goes to the one address."""
    try:
        with httpx.Client(transport=transport(), timeout=15.0, follow_redirects=False) as client:
            response = client.request(method, url, **request)
    except httpx.TransportError:
        raise ChatGptError("busy", UNREACHABLE) from None
    try:
        body = response.json() if response.content else {}
    except ValueError:
        body = {}
    if response.is_success and isinstance(body, dict):
        return body
    if response.status_code == 429 or response.status_code >= 500:
        raise ChatGptError("busy", TROUBLE)
    raise _Refused(code_in(body))


def _identity(token: str, client_id: str, nonce: str) -> dict[str, Any]:
    """Who signed in, once it is sure that OpenAI says so, to this client and in answer to this sign-in."""
    # Imported here: it takes a moment to load, and only a sign-in needs it.
    import jwt

    try:
        key = jwt.PyJWKSet.from_dict(_call("GET", SIGNING_KEYS))[jwt.get_unverified_header(token)["kid"]].key
        who = jwt.decode(token, key, algorithms=["RS256"], issuer=ISSUER, audience=client_id, leeway=60, options={"require": ["iss", "aud", "sub", "exp", "iat", "nonce"]})
    except (jwt.ExpiredSignatureError, jwt.ImmatureSignatureError):
        raise ChatGptError("failed", CLOCK) from None
    except (jwt.PyJWTError, KeyError):
        raise ChatGptError("failed", NOT_FINISHED) from None
    if not secrets.compare_digest(str(who["nonce"]).encode(), nonce.encode()):
        raise ChatGptError("failed", NOT_FINISHED)
    return who


class _Listener:
    """The one door AIHawk opens, for the time of a sign-in: a port on this computer alone, to which the browser brings the answer."""

    def __init__(self, state: str) -> None:
        self.state = state
        self.answer: asyncio.Future[dict[str, str]] = asyncio.get_running_loop().create_future()

    async def open(self) -> str:
        """The address the browser is to come back to."""
        self._server = await asyncio.start_server(self._hear, "127.0.0.1", 0)
        return f"http://127.0.0.1:{self._server.sockets[0].getsockname()[1]}{CALLBACK}"

    def close(self) -> None:
        self._server.close()

    async def _hear(self, reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
        given = None
        try:
            # Whole, or closing would cut the answer off. A browser also opens connections on which it never says anything.
            async with asyncio.timeout(10):
                request = await reader.readuntil(b"\r\n\r\n")
            method, target, _ = request.split(b"\r\n")[0].decode("ascii").split(" ")
            page = urlsplit(target)
            pairs = parse_qsl(page.query)
            asked = method == "GET" and page.path == CALLBACK
            # Only OpenAI's answer to this sign-in has the state: whatever else knocks is sent away, and the wait goes on.
            if asked and len(dict(pairs)) == len(pairs) and secrets.compare_digest(dict(pairs).get("state", "").encode(), self.state.encode()):
                given = dict(pairs)
            status, words = ("200 OK", "Go back to AIHawk. You can close this tab.") if given else ("404 Not Found", "There is nothing here.")
            body = PAGE.format(words).encode()
            head = f"HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {len(body)}\r\n"
            writer.write(f"{head}Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n".encode() + body)
            await writer.drain()
        except (OSError, ValueError, EOFError, asyncio.LimitOverrunError):
            # OSError is a TimeoutError too.
            pass
        finally:
            writer.close()
            if given and not self.answer.done():
                self.answer.set_result(given)


class ChatGpt:
    """The ChatGPT account this computer is signed in to. What talks to OpenAI here blocks, and is called in a thread: a renewal that
    has begun then ends, also when AIHawk is closed meanwhile. The token before it is dead by then, and the new one has to be kept."""

    def __init__(self, config: Config) -> None:
        self._file = config.chatgpt_file
        self._lock = config.data_dir / "chatgpt.lock"

    def _read(self) -> dict[str, Any]:
        try:
            kept = json.loads(self._file.read_text(encoding="utf-8"))
        except (FileNotFoundError, ValueError):
            return {}
        return kept if isinstance(kept, dict) else {}

    def _write(self, kept: dict[str, Any]) -> None:
        save_private(self._file, json.dumps(kept, indent=2))

    @contextmanager
    def _alone(self) -> Iterator[None]:
        try:
            with locked(self._lock):
                yield
        except Busy:
            raise ChatGptError("busy", "Another window of AIHawk is busy with ChatGPT. Try again in a minute.") from None

    def signed_in(self) -> bool:
        return bool(self._read().get("refresh_token"))

    def email(self) -> str:
        """The account signed in to, or the last one that was; empty when there was none."""
        return str(self._read().get("email") or "")

    def model(self) -> str:
        """The model the person chose; empty when they left it to ChatGPT."""
        return str(self._read().get("model") or "")

    def choose_model(self, slug: str) -> None:
        with self._alone():
            self._write({**self._read(), "model": slug})

    # Signing in.

    async def sign_in(self, show: Callable[[str], Any], another: bool = False) -> None:
        """Signs in, in the person's browser: `show` is given the address to open. The account of last time, if there was one, unless
        `another` is asked for."""
        kept = self._read()
        # Names this computer to OpenAI, and says nothing about it. Made once.
        host_id = kept.get("host_id") or f"urn:uuid:{uuid.uuid4()}"
        if not kept.get("host_id"):
            self._write({**kept, "host_id": host_id})
        before = {} if another else kept
        client_id = before.get("client_id", "")
        state, nonce, verifier = (secrets.token_urlsafe(48) for _ in range(3))
        listener = _Listener(state)
        try:
            address = await listener.open()
            asked = {
                "client_id": client_id or NEW_CLIENT, "ext_agent_host_id": host_id, "response_type": "code", "redirect_uri": address, "scope": SCOPES,
                "resource": RESOURCE, "state": state, "nonce": nonce, "code_challenge_method": "S256",
                "code_challenge": base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).rstrip(b"=").decode(),
                **({"login_hint": before.get("email", "")} if client_id else {"agent_name_hint": "AIHawk"}),
                # Without it, someone who did not allow the plan last time would not be asked again.
                **({"prompt": "consent"} if before.get("declined") else {}),
            }  # fmt: skip
            show(f"{AUTHORIZE}?{urlencode(asked, quote_via=quote)}")
            async with asyncio.timeout(PATIENCE):
                answer = await listener.answer
        except TimeoutError:
            raise ChatGptError("failed", TOO_SLOW) from None
        finally:
            listener.close()
        if "error" in answer:
            raise ChatGptError("failed", SAID_NO if answer["error"] == "access_denied" else NOT_FINISHED)
        issued = answer.get("client_id", client_id)
        if not answer.get("code") or issued in ("", NEW_CLIENT) or client_id not in ("", issued):
            raise ChatGptError("failed", NOT_FINISHED)
        proof = {"code": answer["code"], "code_verifier": verifier, "redirect_uri": address}
        await asyncio.to_thread(self._finish, before, host_id, issued, proof, nonce)

    def _finish(self, before: dict[str, Any], host_id: str, client_id: str, proof: dict[str, str], nonce: str) -> None:
        """The code of the callback turned into tokens, and kept once it is sure whose they are and what they allow."""
        try:
            given = self._grant("authorization_code", client_id, **proof)
            who = _identity(given["id_token"], client_id, nonce)
            allowed = PLAN_SCOPE in given["scope"].split()
            tokens = _tokens(given) if allowed else {"declined": True}
        except (_Refused, KeyError, TypeError, ValueError, AttributeError):
            raise ChatGptError("failed", NOT_FINISHED) from None
        if before.get("subject") not in (None, who["sub"]):
            raise ChatGptError("failed", OTHER_ACCOUNT)
        with self._alone():
            model = {"model": before["model"]} if "model" in before else {}
            self._write({"host_id": host_id, "client_id": client_id, "subject": who["sub"], "email": str(who.get("email") or ""), **model, **tokens})
        if not allowed:
            raise ChatGptError("not_allowed", NO_PLAN)

    @staticmethod
    def _grant(kind: str, client_id: str, **proof: str) -> dict[str, Any]:
        return _call("POST", TOKEN, data={"grant_type": kind, "client_id": client_id, "resource": RESOURCE, **proof})

    # Being signed in.

    def access_token(self, refused: str = "") -> str:
        """A token that is good for some minutes more, renewed when it is due. With `refused`, one that OpenAI no longer takes: another
        than that. Two runs of AIHawk never renew at once: the second finds what the first got."""
        kept = self._read()
        if not self._good(kept, refused):
            with self._alone():
                kept = self._read()
                if not self._good(kept, refused):
                    kept = self._renewed(kept)
        return str(kept["access_token"])

    @staticmethod
    def _good(kept: dict[str, Any], refused: str) -> bool:
        if not kept.get("refresh_token"):
            raise ChatGptError("signed_out", SIGNED_OUT)
        return kept["access_token"] != refused and kept["expires_at"] - time.time() > MARGIN

    def _renewed(self, kept: dict[str, Any]) -> dict[str, Any]:
        try:
            kept = {**kept, **_tokens(self._grant("refresh_token", kept["client_id"], refresh_token=kept["refresh_token"]))}
        except _Refused as error:
            if str(error) not in OVER:
                raise ChatGptError("failed", TROUBLE) from None
            self._write(_without_tokens(kept))
            raise ChatGptError("signed_out", SIGNED_OUT) from None
        except (KeyError, TypeError, ValueError):
            raise ChatGptError("failed", TROUBLE) from None
        self._write(kept)
        return kept

    def sign_out(self) -> bool:
        """Ends the sign-in, here and at OpenAI; whether OpenAI heard. Which account it was stays, for the next time."""
        with self._alone():
            kept = self._read()
            heard = not kept.get("refresh_token") or self._revoked(kept)
            self._write(_without_tokens(kept))
        return heard

    @staticmethod
    def _revoked(kept: dict[str, Any]) -> bool:
        for pause in (*PAUSES, None):
            try:
                address = str(_call("GET", DISCOVERY).get("revocation_endpoint"))
                if not address.startswith(f"{ISSUER}/"):
                    # The token goes to OpenAI's sign-in, whatever an answer says.
                    return False
                _call("POST", address, data={"token": kept["refresh_token"], "token_type_hint": "refresh_token", "client_id": kept["client_id"]})
                return True
            except _Refused:
                return False
            except ChatGptError:
                if pause is None:
                    return False
                time.sleep(pause)
        return False


def _tokens(given: dict[str, Any]) -> dict[str, Any]:
    return {"access_token": str(given["access_token"]), "refresh_token": str(given["refresh_token"]), "expires_at": time.time() + float(given["expires_in"])}


def _without_tokens(kept: dict[str, Any]) -> dict[str, Any]:
    return {name: kept[name] for name in ("host_id", "client_id", "subject", "email", "model") if name in kept}
