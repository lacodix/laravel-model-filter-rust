#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
name=${1:?usage: test-driver.sh postgres|mysql|mariadb}
case "$name" in
  postgres) port=5432; var=LMF_POSTGRES_URL ;;
  mysql) port=3306; var=LMF_MYSQL_URL ;;
  mariadb) port=3306; var=LMF_MARIADB_URL ;;
  *) printf 'Unsupported test driver\n' >&2; exit 2 ;;
esac
project="lmf-rust-${name}-${BASHPID}"
compose=(docker compose --file compose.test.yml --project-name "$project")
trap '"${compose[@]}" down --volumes' EXIT
"${compose[@]}" up --wait --wait-timeout 180 "$name"
address=$("${compose[@]}" port "$name" "$port")
export "$var=${name}://lmf:local_fixture@${address}/lmf_test"
cargo test --locked --all-features --test drivers "$name" -- --ignored --exact
