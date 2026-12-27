"""AIHawk's folder: the keys, the settings and where everything it remembers is."""

from __future__ import annotations

import os
import re
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import yaml

CONFIG_FILE = "aihawk.yaml"
# The person's key to AIHawk, made for this computer when they sign in. In a file of its own: the file named `key` holds the
# OrcaRouter key, which is another company's and never goes to AIHawk.
ACCOUNT_FILE = "account"
ACCOUNT_ENV = "AIHAWK_KEY"
KEY_FILE = "key"
# The person's ChatGPT sign-in, which goes to OpenAI and to nobody else, and the key with which `aihawk link` takes work from the website.
CHATGPT_FILE = "chatgpt.json"
LINK_FILE = "link"
DEFAULT_BASE_URL = "https://api.orcarouter.ai/v1"
# The variable that holds the OrcaRouter key.
KEY_ENV = "ORCAROUTER_API_KEY"
# Where a person gets a key. A referral link, as the README says.
KEY_URL = "https://www.orcarouter.ai/ref/ref_accd17afb78fc95ac4d7"
# Answers, for each posting, whether it is in line with the candidate, and how sure it is: that is the posting's score.
DEFAULT_DECISION_MODEL = "typesafe/jev-1.14"
# Set in the environment, this run is a trial: everything can be looked at, and no application, approval, answer or purchase is
# sent, nor is anything counted. Read in one place, so what is sent and what is counted can never disagree about it.
DRY_RUN_ENV = "AIHAWK_DRY_RUN"
# What the person types to run AIHawk, when it is not `aihawk`: run.sh starts it without leaving a command of that name behind.
COMMAND_ENV = "AIHAWK_COMMAND"


class ConfigError(Exception):
    """aihawk.yaml or a file it needs says something that cannot be used."""


@dataclass(frozen=True)
class Config:
    workspace: Path
    decision_model: str = DEFAULT_DECISION_MODEL

    @property
    def data_dir(self) -> Path:
        return self.workspace / "data"

    @property
    def store_file(self) -> Path:
        return self.data_dir / "jobs.db"

    @property
    def resume_text(self) -> Path:
        """What the resume says, which the scores are read against."""
        return self.data_dir / "resume.txt"

    @property
    def account_file(self) -> Path:
        return self.workspace / ACCOUNT_FILE

    @property
    def key_file(self) -> Path:
        return self.workspace / KEY_FILE

    @property
    def chatgpt_file(self) -> Path:
        return self.workspace / CHATGPT_FILE

    @property
    def link_file(self) -> Path:
        return self.workspace / LINK_FILE

    def account_key(self) -> str:
        """The key to AIHawk: from the environment, or the one kept when the person signed in on this computer."""
        return _key(ACCOUNT_ENV, self.account_file)

    def account_from_environment(self) -> bool:
        return bool(os.environ.get(ACCOUNT_ENV, "").strip())

    def save_account(self, key: str) -> None:
        save_private(self.account_file, key.strip())

    def api_key(self) -> str:
        """The OrcaRouter key: from the environment, or the one the person typed in."""
        return _key(KEY_ENV, self.key_file)

    def key_from_environment(self) -> bool:
        return bool(os.environ.get(KEY_ENV, "").strip())

    def save_key(self, key: str) -> None:
        save_private(self.key_file, key.strip())

    def link_key(self) -> str:
        """The key of this computer to the website's work, made when the person linked it. It opens nothing else."""
        return _kept(self.link_file)

    def save_link_key(self, key: str) -> None:
        save_private(self.link_file, key.strip())


def _key(variable: str, path: Path) -> str:
    return os.environ.get(variable, "").strip() or _kept(path)


def _kept(path: Path) -> str:
    return path.read_text(encoding="utf-8-sig").strip() if path.is_file() else ""


def save_private(path: Path, text: str) -> None:
    """A secret in a file only its owner reads. It is written beside the old one, made that way from the start, and takes its place
    whole: nobody else can read it even for a moment, and it is never half written."""
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_name(path.name + ".tmp")
    temp.unlink(missing_ok=True)
    with os.fdopen(os.open(temp, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w", encoding="utf-8") as out:
        out.write(text)
    for _ in range(20):
        try:
            os.replace(temp, path)
            return
        except PermissionError:
            # Windows: another run of AIHawk is reading the old one at this moment.
            time.sleep(0.05)
    os.replace(temp, path)


def dry_run() -> bool:
    """Whether this run is a trial that sends nothing."""
    return bool(os.environ.get(DRY_RUN_ENV, "").strip())


def typed(words: str) -> str:
    """A line for the person, with every `aihawk` command in it as they can type it."""
    return re.sub(r"\baihawk(?= [a-z])", lambda _: os.environ.get(COMMAND_ENV) or "aihawk", words)


def default_home() -> Path:
    return Path.home() / ".aihawk"


def read_settings(workspace: Path) -> dict[str, Any]:
    """What aihawk.yaml says. Nothing there yet is a new folder, not an error."""
    path = workspace / CONFIG_FILE
    if not path.is_file():
        return {}
    try:
        raw = yaml.safe_load(path.read_text(encoding="utf-8-sig")) or {}
    except yaml.YAMLError as error:
        raise ConfigError(f"{path} is not valid YAML: {error}") from error
    if not isinstance(raw, dict):
        raise ConfigError(f"{path} must be a mapping of settings")
    return raw


def load_config(workspace: Path) -> Config:
    return Config(workspace, str(read_settings(workspace).get("decision_model") or DEFAULT_DECISION_MODEL))
