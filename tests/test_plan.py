"""The person's ChatGPT plan at work: one fixed task at a time, an answer that is whole and checked, and every refusal in words."""

from __future__ import annotations

import asyncio
import json
from pathlib import Path
from typing import Any

import httpx
import pytest

from aihawk import plan as plans
from aihawk import tasks
from aihawk.chatgpt import ChatGpt, ChatGptError
from aihawk.config import Config
from aihawk.plan import Plan
from fake_openai import LIMIT, FakeOpenAi, failed, refusal, said

RESPONSES = "/v1/responses"
DATA = {
    "resume": "I know Python.",
    "jobs": [{"listingId": f"lst_{number}", "title": "Engineer", "company": "Northwind Robotics", "description": "Say \u2028 and é"} for number in range(3)],
}
DONE = {"type": "response.completed", "response": {"status": "completed"}}


@pytest.fixture
def plan(tmp_path: Path, openai: FakeOpenAi) -> Plan:
    account = ChatGpt(Config(tmp_path))
    openai.sign_in(account)
    return Plan(account)


def ask(plan: Plan) -> dict[str, Any]:
    return asyncio.run(plan.ask("score_jobs", DATA))


def test_half_an_emoji_in_a_job_does_not_cost_the_others_their_scores(plan: Plan, openai: FakeOpenAi) -> None:
    # The website cuts a long text after so many UTF-16 units, which can cut an emoji in half.
    jobs = [{**DATA["jobs"][0], "description": "We build robots \ud83e"}, *DATA["jobs"][1:]]
    assert len(asyncio.run(plan.ask("score_jobs", {**DATA, "jobs": jobs}))["scores"]) == 3
    assert "We build robots ?" in openai.requests()[-1]["input"][0]["content"]


def refused(plan: Plan) -> ChatGptError:
    with pytest.raises(ChatGptError) as error:
        ask(plan)
    return error.value


def test_a_task_goes_out_with_this_programs_own_words_and_shape_and_no_tools(plan: Plan, openai: FakeOpenAi) -> None:
    openai.answer_with = lambda data: {"scores": [{"listingId": "lst_0", "reason": "A line \u2028 of é.", "value": 4}]}
    assert ask(plan) == {"scores": [{"listingId": "lst_0", "reason": "A line of é.", "value": 4}]}
    (request,) = openai.requests()
    assert request["instructions"] == tasks.instructions("score_jobs")
    assert request["text"]["format"] == {"type": "json_schema", "name": "score_jobs", "strict": True, "schema": tasks.schema("score_jobs")}
    assert json.loads(request["input"][0]["content"]) == DATA
    assert request.keys() == {"model", "store", "stream", "input", "instructions", "text"}


def test_the_models_are_the_plans_own_in_its_order_and_the_first_is_used_until_one_is_chosen(plan: Plan, openai: FakeOpenAi) -> None:
    assert asyncio.run(plan.models()) == [("gpt-large", "GPT Large"), ("gpt-small", "GPT Small")]
    ask(plan)
    plan.account.choose_model("gpt-small")
    ask(plan)
    plan.account.choose_model("gpt-hidden")
    ask(plan)
    assert [request["model"] for request in openai.requests()] == ["gpt-large", "gpt-small", "gpt-large"]
    assert len(openai.asked("/v1/models")) == 1


def test_a_plan_with_no_model_cannot_be_used(plan: Plan, openai: FakeOpenAi) -> None:
    openai.models = []
    assert refused(plan).kind == "not_allowed"


@pytest.mark.parametrize("stream", [[failed(LIMIT)], [said('{"scores": ['), failed(LIMIT)], refusal(429, LIMIT)], ids=["first", "midway", "before"])
def test_a_limit_is_said_and_nothing_is_asked_for_a_while(plan: Plan, openai: FakeOpenAi, monkeypatch: pytest.MonkeyPatch, stream: Any) -> None:
    openai.instead[RESPONSES] = [stream]
    error = refused(plan)
    assert error.kind == "limit" and "chatgpt.com/settings/usage" in error.message and "OpenAI's words" not in error.message
    assert plan.resting() and refused(plan).kind == "limit" and len(openai.requests()) == 1
    # The time is over, or the person signed in with another account.
    plan.forget()
    assert ask(plan)["scores"]


def test_the_rest_after_a_limit_ends(plan: Plan, openai: FakeOpenAi, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(plans, "REST", 0.0)
    openai.instead[RESPONSES] = [refusal(429, LIMIT)]
    assert refused(plan).kind == "limit"
    assert ask(plan)["scores"]


def test_an_account_whose_plan_cannot_be_used_is_told_and_not_asked_again(plan: Plan, openai: FakeOpenAi) -> None:
    openai.instead[RESPONSES] = [refusal(403, "subscription_sharing_user_not_eligible")]
    error = refused(plan)
    assert (error.kind, len(openai.requests())) == ("not_allowed", 1) and plan.account.signed_in()


@pytest.mark.parametrize(
    "trouble",
    [refusal(503, "subscription_sharing_usage_unavailable"), httpx.Response(502, text="<html>"), httpx.ReadTimeout("slow"), [failed("server_error")], [said('{"scores": [')]],
    ids=["unavailable", "not json", "no answer", "failed", "cut off"],
)
def test_trouble_at_chatgpt_is_tried_again_a_few_times(plan: Plan, openai: FakeOpenAi, trouble: Any) -> None:
    openai.instead[RESPONSES] = [trouble]
    assert len(ask(plan)["scores"]) == 3 and len(openai.requests()) == 2
    openai.instead[RESPONSES] = [trouble] * 5
    assert refused(plan).kind == "busy" and len(openai.requests()) == 5 and plan.account.signed_in()


@pytest.mark.parametrize(
    "stream",
    [
        [said("I would rather not."), DONE],
        [said('{"scores": [{"listingId": "lst_0", "reason": "Yes", "value": 9}]}'), DONE],
        [DONE],
        [said('{"scores": []}'), {"type": "response.incomplete", "response": {"status": "incomplete"}}],
        [said('{"scores": [{"listingId": "lst_0", "reason": "'), said("x" * 70_000), said('", "value": 4}]}'), DONE],
        [failed("invalid_prompt")],
    ],
    ids=["words", "another shape", "nothing", "incomplete", "endless", "refused"],
)
def test_an_answer_that_is_not_whole_or_not_of_its_shape_is_none(plan: Plan, openai: FakeOpenAi, stream: Any) -> None:
    openai.instead[RESPONSES] = [stream]
    assert refused(plan).kind == "failed" and len(openai.requests()) == 1


def test_a_token_that_ended_early_is_renewed_once(plan: Plan, openai: FakeOpenAi) -> None:
    openai.access.clear()
    assert ask(plan)["scores"]
    assert [form["grant_type"] for form in openai.forms()] == ["authorization_code", "refresh_token"]


def test_a_new_token_that_is_refused_too_ends_the_sign_in(plan: Plan, openai: FakeOpenAi) -> None:
    asyncio.run(plan.models())
    openai.instead[RESPONSES] = [refusal(401, "subscription_sharing_invalid_user")] * 2
    assert refused(plan).kind == "signed_out"
    assert not plan.account.signed_in() and len(openai.revoked) == 1 and len(openai.forms()) == 2


def test_where_the_shape_is_no_setting_it_is_asked_for_in_words_from_then_on(plan: Plan, openai: FakeOpenAi) -> None:
    openai.instead[RESPONSES] = [
        refusal(400, "subscription_sharing_unsupported_capability", param="text.format"),
        [said('```json\n{"scores": [{"listingId": "lst_1", "reason": "Yes", "value": 3}]}\n```'), DONE],
    ]
    assert ask(plan)["scores"][0]["value"] == 3
    ask(plan)
    first, *others = openai.requests()
    assert "text" in first and all("text" not in request and '"listingId"' in request["instructions"] for request in others) and len(others) == 2


def test_a_refusal_that_stays_the_same_without_the_shape_is_the_end_of_it(plan: Plan, openai: FakeOpenAi) -> None:
    openai.instead[RESPONSES] = [refusal(400, "subscription_sharing_unsupported_capability", param="text")] * 5
    assert refused(plan).kind == "failed" and len(openai.requests()) == 2


def test_nothing_of_the_sign_in_is_in_an_error(plan: Plan, openai: FakeOpenAi) -> None:
    openai.instead[RESPONSES] = [httpx.Response(400, json={"error": {"code": "x", "message": f"bad token {plan.account.access_token()}"}})]
    error = refused(plan)
    assert "secret" not in f"{error} {error!r} {error.__cause__!r}"
