"""The dashboard reads only what AIHawk declares it sends: the events and properties of telemetry.EVENTS."""

from __future__ import annotations

import json

from aihawk.telemetry import EVENTS
from fakes import load_script

dashboard = load_script("scripts", "posthog_dashboard")


def test_every_chart_reads_a_declared_event_and_its_declared_properties() -> None:
    assert not {"cost", "price", "amount", "cents"} & set(json.dumps(dashboard.CHARTS).lower().split('"')), "no money on the dashboard"
    for name, query in dashboard.CHARTS:
        source = query["source"]
        for series in source["series"]:
            assert series["event"] in EVENTS, name
            if "breakdownFilter" in source:
                assert source["breakdownFilter"]["breakdown"] in EVENTS[series["event"]], name
            for condition in source.get("properties", []):
                assert condition["key"] in EVENTS[series["event"]], name
