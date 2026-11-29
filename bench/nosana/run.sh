#!/bin/bash
# The GUI benchmarks of experiments/, the builds interleaved run by run.
#   run.sh STAGE...   (warm cold frames launch gpu bench)
. /etc/profile
. /root/display.env
B=/root/gpui/experiments/bench D=/root/docs R=/root/results
export SCRATCH=/root/scratch
mkdir -p $SCRATCH $R /root/cache
LABELS=(iced rune gpui rune-gpu)

# with LABEL CMD...: runs CMD as the build LABEL wants to be run.
with() {
  local label=$1; shift
  if [ $label = rune-gpu ]; then RUNE_CPU_FIRST=off "$@"; else "$@"; fi
}
bin() { echo /root/bin/${1%-gpu}; }
# order ROUND: the labels, starting with a different one each round.
order() { local n=${#LABELS[@]} i; for ((i = 0; i < n; i++)); do echo ${LABELS[((i + $1) % n)]}; done; }
# No window may be left over to weigh on the next run.
left() {
  local n; n=$(swaymsg -t get_tree | jq '[.. | objects | select(.pid? != null)] | length')
  [ "$n" = 0 ] || { echo "LEFTOVER $n windows after $*" >> $R/leftover.log; pkill -9 -f '^/root/bin/'; sleep 1; }
}

for stage in "$@"; do
  echo "STAGE $stage $(date -u +%T) load $(cut -d' ' -f1-3 /proc/loadavg)"
  case $stage in
  warm)
    : > $R/gui-warm.jsonl
    for l in ${LABELS[@]}; do for doc in small manual pictures long; do
      CACHE=/root/cache/$l with $l python3 $B/measure.py $l $(bin $l) $D/$doc.pdf 1 > /dev/null; left prime $l
    done; done
    for round in 0 1 2 3 4 5 6; do for doc in small manual pictures long; do for l in $(order $round); do
      CACHE=/root/cache/$l with $l python3 $B/measure.py $l $(bin $l) $D/$doc.pdf 1 >> $R/gui-warm.jsonl; left warm $l $doc
    done; done; echo "warm round $round done"; done ;;
  cold)
    : > $R/gui-cold.jsonl
    for round in 0 1 2 3 4 5 6; do for doc in small manual; do for l in $(order $round); do
      IDLE=1 with $l python3 $B/measure.py $l $(bin $l) $D/$doc.pdf 1 >> $R/gui-cold.jsonl; left cold $l $doc
    done; done; done ;;
  frames)
    : > $R/frames.jsonl
    for l in iced rune gpui rune-prof; do CACHE=/root/cache/$l python3 $B/frames.py $l /root/bin/$l $D/manual.pdf 1 >/dev/null; left prime $l; done
    for round in 0 1 2 3 4; do for doc in manual long; do for l in iced rune gpui rune-prof; do
      CACHE=/root/cache/$l python3 $B/frames.py $l /root/bin/$l $D/$doc.pdf 1 >> $R/frames.jsonl; left frames $l $doc
    done; done; done ;;
  launch)
    for mode in auto gpu; do
      extra=; [ $mode = gpu ] && extra="RUNE_CPU_FIRST=off"
      EXTRA="$extra" python3 $B/launch.py $mode-cold /root/bin/rune $D/manual.pdf 7 > $R/launch-$mode-cold.jsonl
      CACHE=/root/cache/launch-$mode EXTRA="$extra" python3 $B/launch.py $mode-prime /root/bin/rune $D/manual.pdf 1 >/dev/null
      CACHE=/root/cache/launch-$mode EXTRA="$extra" python3 $B/launch.py $mode-warm /root/bin/rune $D/manual.pdf 7 > $R/launch-$mode-warm.jsonl
      left launch $mode
    done ;;
  gpu)
    : > $R/gpu.jsonl
    for round in 0 1 2 3 4; do for l in $(order $round); do
      CACHE=/root/cache/$l with $l python3 /root/h/gpu.py $l $(bin $l) $D/manual.pdf >> $R/gpu.jsonl; left gpu $l
    done; echo "gpu round $round done"; done ;;
  bench)
    for t in iced rune gpui; do
      (cd /root/$t && cargo bench --locked --bench hot_paths > $R/bench-$t.log 2>&1) || echo "BENCH-FAIL $t"
      echo "bench $t done"
    done ;;
  esac
done
echo RUN-DONE
