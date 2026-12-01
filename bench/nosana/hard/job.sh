#!/bin/bash
# One Nosana job of pdvim's big fuzz and mutation run. ROLE=fuzz, or
# ROLE=mutants SHARD=k/n. Everything goes to /root/out; the job then waits,
# so that the results can be fetched over SSH.
set -x
exec > >(tee -a /root/job.log) 2>&1
OUT=/root/out; mkdir -p $OUT /root/tmp
echo "START $(date -u +%FT%TZ) role=$ROLE shard=$SHARD cores=$(nproc) $(free -g | awk '/Mem:/{print $2}')G $(lscpu | grep 'Model name' | cut -d: -f2 | xargs)" | tee $OUT/status
sed -i '/^NoExtract/s/^/#/' /etc/pacman.conf
grep -q DisableSandbox /etc/pacman.conf || sed -i 's/^\[options\]/[options]\nDisableSandbox/' /etc/pacman.conf
pacman -Syu --noconfirm --needed base-devel clang git rustup fontconfig freetype2 pkgconf python libxkbcommon wayland vulkan-icd-loader > $OUT/pacman.log 2>&1 || { echo SETUP-FAIL >> $OUT/status; sleep infinity; }
rustup toolchain install stable --profile minimal; rustup toolchain install nightly --profile minimal; rustup default stable
export PATH=/root/.cargo/bin:$PATH TMPDIR=/root/tmp CARGO_TERM_COLOR=never
git clone -q https://github.com/djmbritt/pdvim /root/pdvim && cd /root/pdvim && git checkout -q eb9d9221c4b7
echo "SETUP-DONE $(date -u +%T)" >> $OUT/status
case $ROLE in
mutants)
  cargo install --locked cargo-mutants > $OUT/install.log 2>&1 || { echo INSTALL-FAIL >> $OUT/status; sleep infinity; }
  cargo mutants --version >> $OUT/status
  cargo mutants --list | wc -l | sed 's/^/MUTANTS-TOTAL /' >> $OUT/status
  echo "RUN $(date -u +%T)" >> $OUT/status
  cargo mutants -j ${JOBS:-8} --shard $SHARD -o $OUT > $OUT/mutants.log 2>&1
  echo "MUTANTS-EXIT $? $(date -u +%T)" >> $OUT/status ;;
fuzz)
  cargo install --locked --version 0.13.2 cargo-fuzz > $OUT/install.log 2>&1 || { echo INSTALL-FAIL >> $OUT/status; sleep infinity; }
  cd fuzz && cargo +nightly fuzz build > $OUT/build.log 2>&1 || { echo BUILD-FAIL >> $OUT/status; tail -30 $OUT/build.log; sleep infinity; }
  echo "RUN $(date -u +%T)" >> $OUT/status
  for t in pdf formats config command keys modes reader; do
    ( mkdir -p $OUT/fuzz/$t && cd $OUT/fuzz/$t && /root/pdvim/fuzz/run.sh $t ${SECONDS_EACH:-10800} -fork=${WORKERS:-4} > run.log 2>&1; echo "FUZZ-EXIT $t $? $(date -u +%T)" >> $OUT/status ) &
  done
  wait
  cd /root/pdvim/fuzz && ls corpus | while read t; do echo "CORPUS $t $(ls corpus/$t | wc -l)"; done >> $OUT/status
  cp -r artifacts $OUT/artifacts 2>/dev/null
  echo "ARTIFACTS $(find artifacts -type f 2>/dev/null | wc -l)" >> $OUT/status ;;
esac
echo "DONE $(date -u +%T)" >> $OUT/status
sleep infinity
