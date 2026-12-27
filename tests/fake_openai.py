"""OpenAI as the tests see it: the sign-in with ChatGPT, for one invented person, and the models their plan answers with. It keeps to
https://developers.openai.com/siwc/token-sharing-open-source, refuses what is refused there, and records every call."""

from __future__ import annotations

import asyncio
import base64
import hashlib
import json
import time
from collections.abc import Callable
from functools import cache
from typing import Any
from urllib.parse import parse_qsl, urlencode, urlsplit

import httpx
import jwt
from cryptography.hazmat.primitives.asymmetric import rsa

from aihawk.chatgpt import ChatGpt

ISSUER = "https://auth.openai.com"
SCOPES = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct"
# What the documentation names as not taken on a person's plan.
NOT_TAKEN = {
    "background", "conversation", "max_output_tokens", "max_tool_calls", "metadata", "moderation", "multi_agent", "previous_response_id", "prompt",
    "prompt_cache_retention", "safety_identifier", "temperature", "top_logprobs", "top_p", "truncation", "user",
}  # fmt: skip


@cache
def signing_key() -> rsa.RSAPrivateKey:
    return rsa.generate_private_key(public_exponent=65537, key_size=2048)


def scored(data: dict[str, Any]) -> dict[str, Any]:
    """Scores for every job asked about: 5, 4, 3, 2, 1 and again."""
    return {"scores": [{"listingId": job["listingId"], "reason": f"You know what {job['company']} asks for.", "value": 5 - at % 5} for at, job in enumerate(data["jobs"])]}


class FakeOpenAi:
    def __init__(self) -> None:
        self.calls: list[httpx.Request] = []
        # Who is signed in to ChatGPT in the browser, and what they say there: yes, no, or yes without their plan.
        self.person = "jane"
        self.says = "yes"
        self.clients: dict[str, str] = {}
        self.codes: dict[str, dict[str, str]] = {}
        # The refresh tokens that work, and the ones already used once.
        self.good: dict[str, str] = {}
        self.used: set[str] = set()
        self.access: set[str] = set()
        self.revoked: list[str] = []
        self.models = [{"slug": "gpt-large", "display_name": "GPT Large", "visibility": "list"}, {"slug": "gpt-hidden", "display_name": "Hidden", "visibility": "hide"},
                       {"slug": "gpt-small", "display_name": "GPT Small", "visibility": "list"}]  # fmt: skip
        self.answer_with: Callable[[dict[str, Any]], Any] = scored
        # What to answer instead of the truth, by path: a response, an exception to raise, or the events of a stream.
        self.instead: dict[str, list[Any]] = {}
        self.claims: dict[str, Any] = {}

    def transport(self) -> httpx.MockTransport:
        return httpx.MockTransport(self.answer)

    def asked(self, path: str) -> list[httpx.Request]:
        return [call for call in self.calls if call.url.path == path]

    def forms(self) -> list[dict[str, str]]:
        """What was sent to the token address."""
        return [dict(parse_qsl(call.content.decode())) for call in self.asked("/api/accounts/oauth/token")]

    def requests(self) -> list[dict[str, Any]]:
        """What the models were asked."""
        return [json.loads(call.content) for call in self.asked("/v1/responses")]

    def sign_in(self, account: ChatGpt) -> None:
        """The person signs in, with a browser that does what it is sent to do."""

        async def both() -> None:
            visits = []
            await account.sign_in(lambda url: visits.append(asyncio.create_task(self.visit(url))))
            await visits[0]

        asyncio.run(both())

    # The browser.

    def callback(self, url: str) -> str:
        """Where the browser is sent back to, once the person has answered."""
        page, given = urlsplit(url), dict(parse_qsl(urlsplit(url).query))
        assert f"{page.scheme}://{page.netloc}{page.path}" == f"{ISSUER}/api/accounts/authorize"
        back = urlsplit(given["redirect_uri"])
        assert (back.scheme, back.hostname, back.path) == ("http", "127.0.0.1", "/auth/callback") and back.port
        assert given["ext_agent_host_id"].startswith("urn:uuid:") and given["response_type"] == "code" and given["code_challenge_method"] == "S256"
        assert given["scope"] == SCOPES and given["resource"] == "https://api.openai.com/v1"
        new = given["client_id"] == "dynamic_agent_client"
        assert ("agent_name_hint" in given) == new and min(len(given[name]) for name in ("state", "nonce", "code_challenge")) >= 43
        if self.says == "no":
            return f"{given['redirect_uri']}?{urlencode({'error': 'access_denied', 'state': given['state']})}"
        client = f"oaiapp_{self.person}" if new else given["client_id"]
        self.clients[client] = self.person
        code = f"code_{len(self.codes)}"
        granted = SCOPES if self.says == "yes" else SCOPES.replace(" chatgpt.tokens.use.direct", "")
        self.codes[code] = {**given, "client_id": client, "granted": granted}
        # The client's name comes back on the first sign-in only.
        return f"{given['redirect_uri']}?{urlencode({'code': code, 'scope': granted, 'state': given['state'], **({'client_id': client} if new else {})})}"

    async def visit(self, url: str) -> httpx.Response:
        """The person opens the address, answers, and their browser goes back to AIHawk."""
        async with httpx.AsyncClient(trust_env=False) as browser:
            return await browser.get(self.callback(url))

    # The servers.

    def answer(self, request: httpx.Request) -> httpx.Response:
        self.calls.append(request)
        assert request.url.scheme == "https" and request.url.host in ("auth.openai.com", "api.openai.com")
        planned = self.instead.get(request.url.path, [])
        scripted = planned.pop(0) if planned else None
        if isinstance(scripted, Exception):
            raise scripted
        if isinstance(scripted, httpx.Response):
            return scripted
        if request.url.path == "/.well-known/jwks.json":
            public = json.loads(jwt.algorithms.RSAAlgorithm.to_jwk(signing_key().public_key()))
            return httpx.Response(200, json={"keys": [{**public, "kid": "key-1", "use": "sig", "alg": "RS256"}]})
        if request.url.path == "/.well-known/openid-configuration":
            return httpx.Response(200, json={"issuer": ISSUER, "revocation_endpoint": f"{ISSUER}/api/accounts/oauth/revoke"})
        if request.url.path == "/api/accounts/oauth/token":
            return self.token(dict(parse_qsl(request.content.decode())))
        if request.url.path == "/api/accounts/oauth/revoke":
            return self.revoke(dict(parse_qsl(request.content.decode())))
        if request.headers.get("authorization", "").removeprefix("Bearer ") not in self.access:
            return httpx.Response(401, json={"error": {"code": "subscription_sharing_invalid_user", "message": "no"}})
        if request.url.path == "/v1/models":
            return httpx.Response(200, json={"models": self.models})
        assert (request.method, request.url.path) == ("POST", "/v1/responses")
        return self.respond(json.loads(request.content), scripted)

    def token(self, form: dict[str, str]) -> httpx.Response:
        assert form["resource"] == "https://api.openai.com/v1" and "client_secret" not in form
        if form["grant_type"] == "authorization_code":
            asked = self.codes.pop(form["code"], None)
            proof = base64.urlsafe_b64encode(hashlib.sha256(form["code_verifier"].encode()).digest()).rstrip(b"=").decode()
            if not asked or (proof, form["redirect_uri"], form["client_id"]) != (asked["code_challenge"], asked["redirect_uri"], asked["client_id"]):
                return httpx.Response(400, json={"error": "invalid_grant"})
            return httpx.Response(200, json={**self.tokens(form["client_id"]), "scope": asked["granted"], "id_token": self.id_token(asked)})
        assert form["grant_type"] == "refresh_token" and "scope" not in form
        given = form["refresh_token"]
        if given in self.used:
            # Someone has a copy: OpenAI ends the sign-in for all of them.
            self.good.clear()
            return httpx.Response(400, json={"error": {"code": "refresh_token_reused"}})
        if self.good.pop(given, None) != form["client_id"]:
            return httpx.Response(400, json={"error": "invalid_grant"})
        self.used.add(given)
        return httpx.Response(200, json=self.tokens(form["client_id"]))

    def tokens(self, client: str) -> dict[str, Any]:
        number = len(self.used) + len(self.good) + len(self.access)
        access, refresh = f"access-secret-{number}", f"refresh-secret-{number}"
        self.access.add(access)
        self.good[refresh] = client
        return {"access_token": access, "refresh_token": refresh, "token_type": "Bearer", "expires_in": 3600}

    def id_token(self, asked: dict[str, str]) -> str:
        now = int(time.time())
        claims = {"iss": ISSUER, "aud": asked["client_id"], "sub": f"user-{self.person}", "email": f"{self.person}@example.com", "iat": now, "exp": now + 3600, "nonce": asked["nonce"]}
        return jwt.encode({**claims, **self.claims}, signing_key(), algorithm="RS256", headers={"kid": "key-1"})

    def revoke(self, form: dict[str, str]) -> httpx.Response:
        assert form["token_type_hint"] == "refresh_token" and form["client_id"] in self.clients
        self.revoked.append(form["token"])
        self.good.pop(form["token"], None)
        return httpx.Response(200)

    def respond(self, asked: dict[str, Any], events: list[Any] | None) -> httpx.Response:
        assert not NOT_TAKEN & set(asked) and asked["store"] is False and asked["stream"] is True and "tools" not in asked
        assert [item["role"] for item in asked["input"]] == ["user"]
        if events is None:
            text = json.dumps(self.answer_with(json.loads(asked["input"][0]["content"])), ensure_ascii=False)
            # In pieces, as a model writes it.
            events = [said(text[at : at + 40]) for at in range(0, len(text), 40)] + [{"type": "response.completed", "response": {"status": "completed"}}]
        stream = "".join(f"event: {event['type']}\ndata: {json.dumps(event, ensure_ascii=False)}\n\n" for event in events).encode()
        return httpx.Response(200, headers={"Content-Type": "text/event-stream"}, content=stream)


def said(text: str) -> dict[str, Any]:
    return {"type": "response.output_text.delta", "delta": text}


def refusal(status: int, code: str, **more: Any) -> httpx.Response:
    return httpx.Response(status, json={"error": {"code": code, "message": "in OpenAI's words", **more}})


def failed(code: str) -> dict[str, Any]:
    return {"type": "response.failed", "response": {"status": "failed", "error": {"code": code, "message": "in OpenAI's words"}}}


LIMIT = "subscription_sharing_usage_limit_exceeded"
