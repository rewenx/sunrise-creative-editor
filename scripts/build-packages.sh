#!/bin/sh
set -eu
cd "$(dirname "$0")/../client"
cargo sunrise-mod build
