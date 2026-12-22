#!/usr/bin/env bash
# Local gate for platforms that do not run a hosted CI.
#
# Runs the formatting, clippy, feature-slice, doc-test and test gates in one
# command. A failing test is retried once within the same run, because a shared
# host can make a timing-sensitive assertion fail under load; a test that fails
# both attempts is a regression, one that passes the retry is reported as
# flaky. Pass --strict to treat the first failure as final.

set -u
DIR=$(realpath "$0") && DIR=${DIR%/*}
cd "$DIR"

strict=0
miri=0
for arg in "$@"; do
  case "$arg" in
    --strict) strict=1 ;;
    --miri) miri=1 ;;
    -h | --help)
      cat <<'TXT'
usage: ./gate.sh [--strict] [--miri]

  --strict  a single test failure fails the gate without a retry
  --miri    also run the per-package Miri suite (slow)
TXT
      exit 0
      ;;
    *)
      echo "unknown argument: $arg" >&2
      exit 2
      ;;
  esac
done

load_start=$(cut -d' ' -f1-3 /proc/loadavg 2>/dev/null || echo "unknown")
echo "gate start, load $load_start"

run() {
  echo "+ $*"
  "$@"
}

run cargo +nightly fmt --all -- --check || exit 1
run cargo +nightly clippy --workspace --tests --all-targets --all-features -- -D warnings -W clippy::absolute_paths || exit 1
run bun tool/sliceCheck.js || exit 1
if [ "$miri" = 1 ]; then
  run bun tool/miriTest.js || exit 1
fi

run cargo +nightly test --doc --workspace --all-features || exit 1

# Intra-doc links are resolved only by `cargo doc`; the doc-test run above
# compiles the examples without checking them, so a renamed or privatized item
# leaves a link that readers cannot follow. Denying warnings here also covers
# invalid HTML tags and redundant explicit link targets.
run env RUSTDOCFLAGS="-D warnings" cargo +nightly doc --workspace --all-features --no-deps || exit 1

# nextest retries a failing test in place; a test that fails both attempts is a
# regression, one that passes the retry is reported as flaky.
retries=1
[ "$strict" = 1 ] && retries=0
if run ./test.sh --no-fail-fast --retries "$retries"; then
  echo "gate pass, load $(cut -d' ' -f1-3 /proc/loadavg 2>/dev/null || echo unknown)"
  exit 0
fi
echo "gate fail: the test run failed, load $(cut -d' ' -f1-3 /proc/loadavg 2>/dev/null || echo unknown)"
exit 1
