#!/bin/bash
# A clean, timed release build of each toolkit's pdvim, one after another.
out=/root/results; mkdir -p $out /root/bin
. /etc/profile
for t in ${@:-iced rune gpui}; do
  cd /root/$t
  cargo fetch -q --locked
  start=$(date +%s.%N)
  cargo build --release --locked > $out/build-$t.log 2>&1 || { echo "BUILD-FAIL $t"; tail -30 $out/build-$t.log; continue; }
  end=$(date +%s.%N)
  cp target/release/pdvim /root/bin/$t
  printf '{"label":"%s","build_s":%.1f,"bytes":%s,"compiled":%s,"locked":%s,"needed":%s}\n' $t \
    $(echo "$end - $start" | bc) $(stat -c %s /root/bin/$t) \
    $(grep -c '^ *Compiling' $out/build-$t.log) $(grep -c '^name = ' Cargo.lock) \
    $(readelf -d /root/bin/$t | grep -c NEEDED) | tee -a $out/build.jsonl
done
[ -x /root/bin/rune-prof ] && { echo BUILD-DONE; exit; }
cd /root/rune
CARGO_TARGET_DIR=/root/rune-prof cargo build --release --locked --features frame-profile > $out/build-rune-prof.log 2>&1 && cp /root/rune-prof/release/pdvim /root/bin/rune-prof
echo BUILD-DONE
