"""The commit this code was built from. `git archive` (which is what GitHub's archive download uses) fills in the commit's date and
short hash here, because .gitattributes marks this file export-subst. A clone, an editable install or a test run leaves it as
it is: telemetry.py reads it and says "dev"."""

BUILD = "$Format:%cs %h$"
