#!/bin/bash
# pdvim's fuzz and mutation rerun on Nosana. ROLE=fuzz, or ROLE=mutants
# CHUNK=k/n with RANGES (indices of the untested mutants) and LIST_SHA.
# The job stops its work before the deployment's timeout, prints its results
# between RESULTS-BEGIN and RESULTS-END (a base64 tar.gz), and exits, so that
# Nosana keeps them in the job's log.
exec 2>&1
OUT=/root/out; mkdir -p $OUT /root/tmp
log() { echo "STATUS $(date -u +%T) $*" | tee -a $OUT/status; }
finish() {
  log "FINISH $1"
  cd /root && tar czf /root/results.tgz out --exclude='out/fuzz/*/corpus' 2>/dev/null
  echo "RESULTS-BEGIN $(stat -c %s /root/results.tgz)"; base64 -w 76 /root/results.tgz; echo "RESULTS-END"
  # The log is collected after the job ends: give it time to flush, and a
  # window to fetch /root/results.tgz over SSH.
  sleep 900
  exit 0
}
log "START role=$ROLE chunk=$CHUNK cores=$(nproc) ram=$(free -g | awk '/Mem:/{print $2}')G cpu=$(lscpu | grep 'Model name' | cut -d: -f2 | xargs)"
sed -i '/^NoExtract/s/^/#/' /etc/pacman.conf
grep -q DisableSandbox /etc/pacman.conf || sed -i 's/^\[options\]/[options]\nDisableSandbox/' /etc/pacman.conf
pacman -Syu --noconfirm --needed base-devel clang git rustup fontconfig freetype2 pkgconf python libxkbcommon wayland vulkan-icd-loader > $OUT/pacman.log 2>&1 || finish SETUP-FAIL
rustup toolchain install stable --profile minimal > /dev/null 2>&1; rustup toolchain install nightly --profile minimal > /dev/null 2>&1; rustup default stable > /dev/null
export PATH=/root/.cargo/bin:$PATH TMPDIR=/root/tmp CARGO_TERM_COLOR=never
git clone -q https://github.com/djmbritt/pdvim /root/pdvim && cd /root/pdvim && git checkout -q eb9d9221c4b7 || finish CLONE-FAIL
log SETUP-DONE
case $ROLE in
mutants)
  cargo install --locked --version 27.1.0 cargo-mutants > $OUT/install.log 2>&1 || finish INSTALL-FAIL
  cargo mutants --list > $OUT/all-mutants.txt 2>/dev/null
  [ "$(sha256sum < $OUT/all-mutants.txt | cut -d' ' -f1)" = "$LIST_SHA" ] || finish LIST-MISMATCH
  echo "$PICK_PY" | base64 -d > /root/pick.py
  python3 -I /root/pick.py $OUT/all-mutants.txt "$RANGES" ${CHUNK%/*} ${CHUNK#*/} >> .cargo/mutants.toml 2>> $OUT/status
  cargo mutants --list > $OUT/chunk.txt 2>/dev/null; log "CHUNK $(wc -l < $OUT/chunk.txt) mutants"
  log RUN
  timeout ${LIMIT:-15000} cargo mutants -j ${JOBS:-8} -o $OUT > $OUT/mutants.log 2>&1
  log "MUTANTS-EXIT $?"
  rm -rf $OUT/mutants.out/log $OUT/mutants.out/diff $OUT/mutants.out/debug.log $OUT/mutants.out/mutants.json $OUT/mutants.out/lock.json; gzip -9 $OUT/mutants.log $OUT/all-mutants.txt
  finish DONE ;;
fuzz)
  cargo install --locked --version 0.13.2 cargo-fuzz > $OUT/install.log 2>&1 || finish INSTALL-FAIL
  cd fuzz && cargo +nightly fuzz build > $OUT/build.log 2>&1 || finish BUILD-FAIL
  log RUN
  export ASAN_OPTIONS=allocator_may_return_null=1
  for t in pdf formats config command keys modes reader; do
    ( mkdir -p $OUT/fuzz/$t && cd $OUT/fuzz/$t && /root/pdvim/fuzz/run.sh $t ${SECONDS_EACH:-10800} -fork=${WORKERS:-4} -ignore_crashes=1 -ignore_ooms=1 -ignore_timeouts=1 > run.log 2>&1; log "FUZZ-EXIT $t $?" ) &
  done
  wait
  for t in pdf formats config command keys modes reader; do log "LAST $t $(grep -E '^#[0-9]+' $OUT/fuzz/$t/run.log | tail -1)"; gzip -9 $OUT/fuzz/$t/run.log; done
  ls corpus | while read t; do log "CORPUS $t $(ls corpus/$t | wc -l)"; done
  mkdir -p $OUT/artifacts; for t in artifacts/*; do find $t -type f -size -1M | head -15 | while read f; do mkdir -p $OUT/$t; cp $f $OUT/$t/; done; done
  log "ARTIFACTS $(find artifacts -type f | wc -l) kept $(find $OUT/artifacts -type f | wc -l)"
  finish DONE ;;
esac
