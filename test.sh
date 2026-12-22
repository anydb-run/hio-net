#!/usr/bin/env bash

set -e
DIR=$(realpath $0) && DIR=${DIR%/*}
cd $DIR
set -x
cargo nextest run --all-features --failure-output immediate --status-level slow --final-status-level slow --show-progress=none "$@"
