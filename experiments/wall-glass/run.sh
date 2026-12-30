#!/bin/sh
cd "$(dirname "$0")" && mkdir -p results
WALL_LABEL="$1" ./target/release/wall-glass > "results/$1.log" 2>&1 & P=$!
( i=0; while [ $i -lt "${2:-80}" ]; do sleep 1; kill -0 $P 2>/dev/null || exit 0; i=$((i+1)); done; echo "timed out" >> "results/$1.log"; kill $P ) &
wait $P; cat "results/$1.log"
