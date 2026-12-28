#!/usr/bin/env bash
# Voller Prüflauf unter Linux (WSL Ubuntu, Benutzer `ci`): fmt, Testliste, clippy, alle Tests
# (nextest), Doku-Tests, Messtests im Release-Build, cargo deny.
#
# Prüft einen festen Stand in einem frischen Klon im WSL-Home (nicht im Windows-Arbeitsordner).
# Von Windows aus startet man es am einfachsten über `tools/pruefung.ps1 -Linux`.
#
#   tools/pruefung.sh <commit-oder-zweig> [--behalten] [--jobs N] [--quelle /mnt/d/...]
#
# Nur ein Lauf gleichzeitig: weitere warten auf /tmp/planora-pruefung.lock.
# Am Ende werden Klon und target gelöscht (WSL-Platte), außer mit --behalten.
# Ergebnis: ~/pruefung-logs/<zeit>-<stand>.log; letzte Zeile "ERGEBNIS: GRUEN" oder "ROT".
set -u

STAND=""
BEHALTEN=0
JOBS=8
QUELLE=/mnt/d/Testumgebung/PlanoraCAD
while [ $# -gt 0 ]; do
    case "$1" in
        --behalten) BEHALTEN=1 ;;
        --jobs) JOBS="$2"; shift ;;
        --quelle) QUELLE="$2"; shift ;;
        *) STAND="$1" ;;
    esac
    shift
done
[ -n "$STAND" ] || { echo "Aufruf: tools/pruefung.sh <commit-oder-zweig> [--behalten] [--jobs N]"; exit 2; }

export PATH="$HOME/.cargo/bin:/usr/local/bin:$PATH"
# Ohne Debug-Angaben und ohne inkrementelles Bauen: target ~10x kleiner, siehe CLAUDE.md.
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 \
    CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_BUILD_JOBS="$JOBS" CARGO_TERM_COLOR=never

LOGDIR="$HOME/pruefung-logs"
mkdir -p "$LOGDIR"
NAME="$(date +%Y%m%d-%H%M%S)-$(echo "$STAND" | tr '/' '-')"
LOG="$LOGDIR/$NAME.log"
ARBEIT="$HOME/pruefung/$NAME"
export CARGO_TARGET_DIR="$HOME/pruefung/target-$NAME"

exec 9>/tmp/planora-pruefung.lock
if ! flock -n 9; then
    echo "Ein anderer Prüflauf läuft, warte ..." | tee -a "$LOG"
    flock 9
fi

: > "$LOG"
ROT=0
ZUSAMMENFASSUNG=""
schritt() {
    local titel="$1"; shift
    local beginn=$SECONDS
    echo "=== $titel: $*" >> "$LOG"
    "$@" >> "$LOG" 2>&1
    local rc=$?
    local dauer=$((SECONDS - beginn))
    echo "--- EXIT $rc ($((dauer / 60)) min $((dauer % 60)) s)" >> "$LOG"
    [ $rc -eq 0 ] || ROT=1
    ZUSAMMENFASSUNG+="$(printf '%-28s %s  %3d min %02d s' "$titel" "$([ $rc -eq 0 ] && echo OK || echo FEHLER)" $((dauer / 60)) $((dauer % 60)))"$'\n'
}

GESAMT=$SECONDS
mkdir -p "$HOME/pruefung"
git -c safe.directory='*' clone -q "$QUELLE" "$ARBEIT" >> "$LOG" 2>&1 || { echo "Klonen fehlgeschlagen" >> "$LOG"; exit 3; }
cd "$ARBEIT" || exit 3
git -c advice.detachedHead=false checkout -q "$STAND" >> "$LOG" 2>&1 \
    || git -c advice.detachedHead=false checkout -q "origin/$STAND" >> "$LOG" 2>&1 \
    || { echo "Stand $STAND nicht gefunden" >> "$LOG"; exit 3; }
echo "Stand: $(git log --oneline -1)" >> "$LOG"

schritt "fmt" cargo fmt --all -- --check
schritt "Testliste (all.rs)" python3 tools/bundle-tests.py --check
schritt "clippy" cargo clippy --workspace --all-targets -- -D warnings
# Der Schalter für ferngesteuerte Handtests ist sonst nirgends mitgebaut.
schritt "clippy (Fernsteuerung)" cargo clippy -p planora-app --lib --bins --features fernsteuerung-test -- -D warnings
schritt "Tests (nextest)" cargo nextest run --workspace --no-fail-fast --test-threads 16
schritt "Doku-Tests" cargo test --workspace --doc
# Messtests im Release-Build. Viele haben knappe Zeitgrenzen (einige ms) und laufen darum
# einzeln nacheinander; nur die schweren Kernel-Reihen (ohne knappe Grenzen) laufen parallel.
MESS_PAKETE="planora-sketch planora-feature planora-app planora-kernel planora-render planora-project"
messtests() {
    local p args=() rc=0
    for p in $MESS_PAKETE; do args+=(-p "$p"); done
    cargo nextest run --cargo-profile release "${args[@]}" --run-ignored only --no-fail-fast \
        -E 'package(planora-kernel)' || rc=1
    cargo nextest run --cargo-profile release "${args[@]}" --run-ignored only --no-fail-fast \
        -E 'not package(planora-kernel)' --test-threads 1 || rc=1
    # Aus planora-mesh nur die Zeitmessung „Nach Begrenzung“; die übrigen ignorierten Reihen dort
    # sind lange Genauigkeitsläufe ohne Zeitgrenze.
    cargo nextest run --cargo-profile release -p planora-mesh --run-ignored only --no-fail-fast \
        -E 'test(/^inside_timing::/)' --test-threads 1 || rc=1
    # Aus planora-drawing nur die Zeitmessung der Gewinde; die übrigen ignorierten Tests dort
    # schreiben Musterblätter.
    cargo nextest run --cargo-profile release -p planora-drawing --run-ignored only --no-fail-fast \
        -E 'test(/^modeled_thread::/)' --test-threads 1 || rc=1
    return $rc
}
schritt "Messtests (release, ignored)" messtests
schritt "cargo deny" cargo deny check
# SDK (sdk/) und Beispiel-Plug-ins (plugins/) sind eigene Arbeitsbereiche mit eigenem Cargo.lock.
# --locked: ein veralteter Lockfile fällt auf, statt still neu geschrieben zu werden (der
# Quell-Hash der Plug-in-Pakete zählt ihn mit).
schritt "Lockfiles sdk/ plugins/" bash -c 'cd sdk && cargo tree --locked --workspace --depth 0 && cd ../plugins && cargo tree --locked --workspace --depth 0'
schritt "SDK" bash -c 'cd sdk && cargo fmt --all --check && cargo clippy --locked --workspace --all-targets -- -D warnings && cargo test --locked --workspace --no-fail-fast && cargo deny check'

cd "$HOME"
if [ $BEHALTEN -eq 0 ]; then
    rm -rf "$ARBEIT" "$CARGO_TARGET_DIR"
fi
DAUER=$((SECONDS - GESAMT))
{
    echo
    echo "=== ZUSAMMENFASSUNG ($(cd "$HOME" && echo "$STAND"))"
    printf '%s' "$ZUSAMMENFASSUNG"
    grep -E "^ *Summary \[" "$LOG" | sed 's/^ */Tests: /'
    echo "Gesamt: $((DAUER / 60)) min $((DAUER % 60)) s"
    echo "Platte: $(df -h / | tail -1 | awk '{print $4 " frei"}')"
    [ $ROT -eq 0 ] && echo "ERGEBNIS: GRUEN" || echo "ERGEBNIS: ROT"
} | tee -a "$LOG"
echo "Log: $LOG"
exit $ROT
