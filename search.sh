#!/usr/bin/env bash

set -e
DIR=$(realpath $0) && DIR=${DIR%/*}
cd $DIR
codegraph sync -q
set -x

exec codegraph explore $@
