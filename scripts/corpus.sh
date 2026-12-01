#!/usr/bin/env bash
# Smoke test on real repositories: format, check that a second run is a
# no-op, and that the code still compiles / parses identically.
#
#   scripts/corpus.sh [WORKDIR]
#
# Needs git; uses python3, node and go for the compile checks when present,
# and uv to check reStructuredText with docutils (scripts/rst_oracle.py).
set -euo pipefail

here="$(cd "$(dirname "$0")/.." && pwd)"
work="${1:-${TMPDIR:-/tmp}/sembrance-corpus}"
mkdir -p "$work"
cargo build --release --quiet --manifest-path "$here/Cargo.toml"
sembrance="$here/target/release/sembrance"

# repo[:subdirectory]; a subdirectory is checked out sparsely and is all
# that gets formatted.
repos=(rust-lang/book serde-rs/serde psf/requests preactjs/preact golang/example
  sphinx-doc/sphinx:doc python/cpython:Doc)
status=0

for entry in "${repos[@]}"; do
  repo="${entry%%:*}"
  dir="$work/$(basename "$repo")"
  if [ ! -d "$dir/.git" ]; then
    if [ "$entry" != "$repo" ]; then
      git clone --quiet --depth 1 --filter=blob:none --sparse "https://github.com/$repo" "$dir"
      git -C "$dir" sparse-checkout set "${entry#*:}"
    else
      git clone --quiet --depth 1 "https://github.com/$repo" "$dir"
    fi
  fi
  git -C "$dir" checkout --quiet -- .
done

for entry in "${repos[@]}"; do
  repo="${entry%%:*}"
  name="$(basename "$repo")"
  dir="$work/$name"
  target="$dir"
  [ "$entry" != "$repo" ] && target="$dir/${entry#*:}"
  echo "== $name"
  start=$(date +%s.%N 2>/dev/null || date +%s)
  "$sembrance" --no-config "$target"
  end=$(date +%s.%N 2>/dev/null || date +%s)
  echo "   time: $(echo "$end - $start" | bc 2>/dev/null || echo '?')s"
  if ! "$sembrance" --no-config --check --quiet "$target"; then
    echo "   FAIL: second run is not a no-op"
    status=1
  fi
done

if command -v uv >/dev/null; then
  for name in requests sphinx cpython; do
    echo "== docutils parse check ($name)"
    uv run --quiet --with docutils python -I "$here/scripts/rst_oracle.py" "$work/$name" || status=1
  done
fi

if command -v python3 >/dev/null; then
  echo "== python AST check (requests)"
  (cd "$work/requests" && python3 -I - <<'PY') || status=1
import ast, subprocess, sys
files = subprocess.run(["git", "diff", "--name-only", "--", "*.py"], capture_output=True, text=True).stdout.split()
def norm(src):
    tree = ast.parse(src)
    for n in ast.walk(tree):
        body = getattr(n, "body", None)
        if isinstance(n, (ast.Module, ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)) and body \
                and isinstance(body[0], ast.Expr) and isinstance(getattr(body[0], "value", None), ast.Constant) \
                and isinstance(body[0].value.value, str):
            body[0].value.value = " ".join(body[0].value.value.split())
    return ast.dump(tree)
bad = [f for f in files if norm(subprocess.run(["git", "show", "HEAD:" + f], capture_output=True, text=True).stdout) != norm(open(f).read())]
print(f"   {len(files)} files changed, {len(bad)} with AST changes beyond docstring whitespace")
sys.exit(1 if bad else 0)
PY
fi

if command -v node >/dev/null; then
  echo "== node --check (preact)"
  (cd "$work/preact" && git diff --name-only -- '*.js' '*.mjs' | while read -r f; do node --check "$f" || exit 1; done) || status=1
fi

if command -v gofmt >/dev/null; then
  echo "== gofmt -l (example)"
  out="$(cd "$work/example" && gofmt -l .)"
  [ -z "$out" ] || { echo "$out"; status=1; }
fi

if command -v cargo >/dev/null; then
  echo "== cargo check (serde)"
  (cd "$work/serde" && cargo check --quiet --workspace 2>&1 | tail -5) || status=1
fi

exit $status
