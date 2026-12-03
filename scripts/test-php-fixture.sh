#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "${1:?pass an isolated PHP reference clone with its dev dependencies installed}"
if [[ $(git rev-parse HEAD) != 2332a8a114bf04dbcefb29b4ef7db65a349069c0 ]]; then
  printf 'Expected the pinned PHP reference checkout\n' >&2
  exit 2
fi
file="tests/Unit/RustPortShared${BASHPID}Test.php"
(set -o noclobber; printf '%s\n' "$(<"$root/tests/php/SharedListingTest.php")" > "$file")
trap 'rm -- "$file"' EXIT
LMF_SHARED_FIXTURE="$root/tests/fixtures/listing.json" LMF_TIMEFRAME_FIXTURE="$root/tests/fixtures/timeframes.json" php vendor/bin/pest "$file" --colors=never
