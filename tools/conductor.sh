#!/usr/bin/env bash
# ConductorBird, the conductor's desktop edition (docs/conductorbird.md):
#   tools/conductor.sh dev|build|install
# The same as `tools/desktop.sh conductor ...`; see that file. ChoirBird for
# the Mac is `tools/desktop.sh choir ...`.
exec bash "$(dirname "$0")/desktop.sh" conductor "$@"
