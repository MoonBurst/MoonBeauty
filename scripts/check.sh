#!/usr/bin/env bash
# Checks for unused functions and for work that repeats when it need not.
#
#   ./scripts/check.sh
#
# 1. The build check. Clippy reports every unused private item, and every
#    warning counts as a failure here.
# 2. Functions that nothing in src/ calls. Clippy cannot report these when
#    they are `pub`, so their names are counted over the whole tree.
# 3. Patterns that do work per item, per keystroke or per frame where the work
#    could be done once.
#
# Sections 2 and 3 list candidates, not faults. A trait method and a function
# reached by its name string are both used: read each one before you change it.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

status=0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Inside the flake's dev shell cargo works as it is; outside it needs nix,
# which marks its shells with IN_NIX_SHELL.
if [ -n "${IN_NIX_SHELL:-}" ]; then cargo_run=(); else cargo_run=(nix develop -c); fi

echo "== 1. build check (clippy, all targets) =="
clippy_out=$("${cargo_run[@]}" cargo clippy --all-targets --message-format short 2>&1 |
    grep -E '^(error|warning|src/)' | grep -v 'Git tree')
if [ -n "$clippy_out" ]; then
    echo "$clippy_out"
    status=1
else
    echo "clean"
fi

echo
echo "== 2. functions that nothing calls (candidates) =="
# The test harness calls a test function by name, so those come out first.
rg -n -B1 -t rust '\bfn +[A-Za-z_][A-Za-z0-9_]*' src |
    awk 'prev ~ /#\[(tokio::)?test\]/ && /:[0-9]+:/ { print } { prev = $0 }' |
    sed -E 's/.*fn +([A-Za-z_][A-Za-z0-9_]*).*/\1/' | sort -u > "$tmp/tests"
# How often every name appears, and how often every name is defined. A name
# seen no more often than it is defined has no call site.
rg -o --no-filename -t rust '\b[A-Za-z_][A-Za-z0-9_]*\b' src | sort | uniq -c > "$tmp/uses"
rg -o --no-filename -t rust '\bfn +[A-Za-z_][A-Za-z0-9_]*' src |
    sed -E 's/^fn +//' | sort | uniq -c > "$tmp/defs"
awk 'NR == FNR { uses[$2] = $1; next }
     {
       if (uses[$2] + 0 <= $1 && $2 != "main" && $2 != "new" && $2 != "default") print $2
     }' "$tmp/uses" "$tmp/defs" |
    sort -u | grep -vxF -f "$tmp/tests" > "$tmp/unused" || true

count=0
while read -r name; do
    [ -z "$name" ] && continue
    count=$((count + 1))
    if [ "$count" -gt 80 ]; then
        echo "... and more"
        break
    fi
    rg -n -t rust "fn ${name}\b" src | head -3
done < "$tmp/unused"
[ "$count" -eq 0 ] && echo "none"
echo "(a trait method and a function reached by name are used too)"

echo
echo "== 3. repeated work (candidates) =="
echo "-- sort with a key that allocates per comparison: use sort_by_cached_key --"
rg -n -t rust 'sort_by_key\(|sort_by\(' src | rg 'to_lowercase|to_uppercase' || echo "none"
echo "-- a lowercase copy made for each item of a test --"
rg -n -t rust '\.(filter|any|find|position|retain)\(.*to_lowercase\(\)' src || echo "none"
echo "-- a map entry chosen by iteration order instead of age --"
# A site that means to drop any entry puts `check-ok:` in the comment above it.
order=$(rg -n -B1 -t rust 'keys\(\)\.next\(\)' src |
    awk '{ line[NR] = $0 }
         END {
           for (i = 1; i <= NR; i++)
             if (line[i] ~ /:[0-9]+:/ && line[i - 1] !~ /check-ok:/) print line[i]
         }')
if [ -z "$order" ]; then echo "none"; else echo "$order"; fi

echo
echo "== done =="
exit $status
