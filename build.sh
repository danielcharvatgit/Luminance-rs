#!/bin/sh
# Builds the release packages into dist/. Kept for scripts and `make dist`;
# everything is done by build.py (see ./build.py --help).
exec python3 "$(dirname "$0")/build.py" "$@"
