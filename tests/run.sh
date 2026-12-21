#!/usr/bin/env bash
# End-to-end tests for the Rattle command line. Run in WSL or Linux after
# ./build-rattle.sh. Set UPDATE=1 to rewrite the expected outputs.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
bin=${OSU_TIMING:-$here/../.build/osu-timing}
fixtures=$here/fixtures
expected=$here/expected
work=$(mktemp -d)
trap 'kill $(jobs -p) 2>/dev/null; rm -rf "$work"' EXIT
failures=0

check() {
    local name=$1
    shift
    local actual
    actual=$("$@" 2>&1)
    if [ "${UPDATE:-}" = 1 ]; then
        printf '%s\n' "$actual" > "$expected/$name.txt"
    elif ! diff -u "$expected/$name.txt" <(printf '%s\n' "$actual") > "$work/diff"; then
        echo "FAIL $name"
        cat "$work/diff"
        failures=$((failures + 1))
        return
    fi
    echo "ok   $name"
}

mkdir -p "$expected"

# Replay parsing, decompression and timing, with the map given explicitly.
for replay in "$fixtures"/*.osr; do
    name=$(basename "$replay" .osr)
    map=$fixtures/timing.osu
    [ "$name" = real ] && map=$fixtures/real.osu
    check "analyze-$name" "$bin" analyze "$replay" "$map"
done
check analyze-real-json bash -c "'$bin' analyze '$fixtures/real.osr' --json | sed 's|$fixtures|FIXTURES|g'"
check wrong-map "$bin" analyze "$fixtures/early.osr" "$fixtures/real.osu"

# Stars and pp. These match rosu-pp 4.0, the reference the pp code is ported from.
check pp-nomod "$bin" pp "$fixtures/real.osu"
check pp-hdhrdt "$bin" pp "$fixtures/real.osu" --mods 88

# Map lookup through osu!.db in each stored layout, with a moved Songs folder.
for version in 20250108 20191105 20131001; do
    install=$work/osu-$version
    python3 "$here/make_install.py" "$install" "$version"
    cp "$fixtures/early.osr" "$fixtures/real.osr" "$work/"
    check "library-$version" bash -c "'$bin' analyze '$work/real.osr' --library '$install' --json | grep -o '\"mapPath\":\"[^\"]*\"' | sed 's|$install|INSTALL|'; '$bin' analyze '$work/early.osr' --library '$install' | grep -E 'offset, so|Matched'"
done

# Finished plays appear in Data/r while the watcher runs.
install=$work/osu-watch
python3 "$here/make_install.py" "$install"
cp "$fixtures/early.osr" "$install/Data/r/old.osr"
"$bin" watch "$install" > "$work/watch.log" &
"$bin" watch "$install" --player Someone > "$work/watch-other.log" &
sleep 2
python3 "$here/make_install.py" stamp "$fixtures/centered.osr" "$install/Data/r/new.osr"
cp "$fixtures/early.osr" "$install/Data/r/stale.osr"
sleep 3
check watch bash -c "sed -E 's|$install|INSTALL|; s|replay [0-9]+|replay TICKS|' '$work/watch.log'"
check watch-other-player bash -c "sed -E 's|$install|INSTALL|' '$work/watch-other.log'"

if [ "$failures" -gt 0 ]; then
    echo "$failures failed"
    exit 1
fi
echo "all passed"
