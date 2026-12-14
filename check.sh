#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
case "$(/usr/bin/uname -sm)" in
    'Linux x86_64') asset=chrono-host-bootstrap-linux-x86_64 ;;
    'Darwin arm64') asset=chrono-host-bootstrap-macos-aarch64 ;;
    *) echo 'Unsupported runner platform' >&2; exit 1 ;;
esac
if [ "$#" -eq 0 ]; then
    /bin/sh .chrono-harness/ci/install.sh
    export CHRONO_CHECK_SOURCE="${CHRONO_CHECK_SOURCE:-local}"
    exec .chrono-harness/bin/chrono-harness check
fi
exec ".chrono-harness/ci/seeds/$asset" component-check-v1 "$0" "${BASH_VERSINFO[0]}" .chrono-harness/ci/native-check.json "$@"
