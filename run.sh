#!/bin/sh
# AIHawk in one command: fetches the newest AIHawk for this computer, checks it, and starts it. Words after it go to
# AIHawk: curl -LsSf <this file> | sh -s -- link chatgpt
set -eu

FROM=https://github.com/feder-cr/Jobs_Applier_AI_Agent/releases/latest/download
HERE="$HOME/.aihawk/bin"

# Beside what AIHawk itself prints, which may go to a program.
say() { echo "$1" >&2; }
stop() { say "$1"; exit 1; }

case "$(uname -s)" in
    Darwin) SYSTEM=macos ;;
    Linux) SYSTEM=linux ;;
    *) stop "AIHawk runs on macOS, Linux and Windows. On Windows, use the command for PowerShell." ;;
esac
case "$(uname -m)" in
    arm64 | aarch64) CHIP=arm64 ;;
    x86_64 | amd64) CHIP=x64 ;;
    *) stop "AIHawk has no program for this computer yet ($(uname -m))." ;;
esac
# A terminal that runs under Rosetta says x86_64 on an Apple chip.
if [ "$SYSTEM" = macos ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ]; then CHIP=arm64; fi
NAME="aihawk-$SYSTEM-$CHIP"

hash_of() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

# The list of hashes says what the newest version is. Without a connection the copy already here starts as it is: AIHawk
# must not need GitHub to open.
mkdir -p "$HERE"
if HASHES="$(curl -fsSL --connect-timeout 5 --max-time 20 "$FROM/SHA256SUMS")"; then
    WANTED="$(printf '%s\n' "$HASHES" | awk -v name="$NAME" '$2 == name { print $1 }')"
    if [ -n "$WANTED" ] && { [ ! -x "$HERE/aihawk" ] || [ "$(hash_of "$HERE/aihawk")" != "$WANTED" ]; }; then
        say "AIHawk: getting the newest version."
        # Beside the old one, and in its place only when it is whole: a run that is open keeps the old file.
        NEW="$(mktemp "$HERE/new.XXXXXX")"
        trap 'rm -f "$NEW"' EXIT
        trap 'exit 1' HUP INT TERM
        if curl -fsSL "$FROM/$NAME.gz" | gzip -dc >"$NEW" && [ "$(hash_of "$NEW")" = "$WANTED" ]; then
            chmod 755 "$NEW"
            mv -f "$NEW" "$HERE/aihawk"
        else
            say "AIHawk's newest version did not arrive whole, so it was thrown away."
            rm -f "$NEW"
        fi
        trap - EXIT HUP INT TERM
    fi
else
    say "AIHawk could not check for its newest version (no connection?). Starting the one on this computer."
fi
[ -x "$HERE/aihawk" ] || stop "AIHawk could not be installed: check your connection and run this again."

# There is no aihawk command on this computer after this: AIHawk's messages say what to type instead.
# shellcheck disable=SC2088  # The person's shell reads it.
AIHAWK_COMMAND="~/.aihawk/bin/aihawk"
export AIHAWK_COMMAND

# Fetched and run in one go, this script stands where AIHawk's input is, so AIHawk gets the terminal's, if there is one.
# As a file, which is how uv keeps it, it has its own.
case "${0##*/}" in
    aihawk | run.sh) exec "$HERE/aihawk" "$@" ;;
esac
if (: </dev/tty) 2>/dev/null; then exec "$HERE/aihawk" "$@" </dev/tty; fi
exec "$HERE/aihawk" "$@" </dev/null
