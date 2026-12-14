"""aihawk [your resume]: one command, the rest happens on the screen it opens."""

from __future__ import annotations

import io
import sys
from pathlib import Path

import click

from aihawk import __version__
from aihawk.config import ConfigError, default_home
from aihawk.database import DatabaseError
from aihawk.plugins import PluginError


@click.command()
@click.version_option(__version__)
@click.option("--rescore", is_flag=True, help="Invalidate stale scores on untried jobs so they are re-scored cleanly.")
@click.option("--refresh-jobs", is_flag=True, help="Refresh job database chunks and discover new postings without invalidating valid scores.")
@click.argument("resume", required=False, type=click.Path(exists=True, dir_okay=False, path_type=Path))
def main(rescore: bool, refresh_jobs: bool, resume: Path | None) -> None:
    """Give it your resume, get the jobs that fit, select them and apply."""
    home = default_home().resolve()
    if rescore:
        from aihawk.config import load_config
        from aihawk.scoring import clear_cache
        from aihawk.store import Store

        clear_cache()
        store = Store(load_config(home).store_file)
        try:
            reset_count = store.invalidate_scores()
        finally:
            store.close()
        click.echo(f"Reset stale scores on {reset_count} untried job(s). Preserved answers, accounts, and application history.")
        if not refresh_jobs and resume is None:
            click.echo("Run `aihawk` (or `aihawk --refresh-jobs`) to discover and score fresh jobs.")
            return

    if refresh_jobs:
        import asyncio

        from aihawk.session import Session

        async def _refresh() -> dict[str, int]:
            session = Session(home)
            try:
                await session.sync(lambda done, total: None, lambda: None)
                new_count = await session.find()
                counters = session.discovery_counters()
                counters["newly_added"] = new_count
                return counters
            finally:
                session.close()

        stats = asyncio.run(_refresh())
        click.echo(
            f"Refreshed job discovery: {stats['newly_added']} new, {stats['location_matched']} location-matched, "
            f"{stats['title_matched']} title-matched, {stats['fresh_available']} fresh available "
            f"({stats['previously_attempted']} previously attempted preserved)."
        )
        if resume is None:
            return
    # Imported here: the interface takes a moment to load, and --help should not wait for it.
    from aihawk.tui import AIHawk

    AIHawk(home, resume.resolve() if resume else None).run()


def run() -> None:
    # A Windows console's code page cannot print every company's name.
    for stream in (sys.stdout, sys.stderr):
        if isinstance(stream, io.TextIOWrapper):
            stream.reconfigure(encoding="utf-8", errors="replace")
    try:
        main()
    except (ConfigError, DatabaseError, PluginError) as error:
        raise SystemExit(f"aihawk: {error}") from error
