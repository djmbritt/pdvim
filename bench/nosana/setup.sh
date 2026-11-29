#!/bin/bash
# Everything the benchmarks need, on a bare Arch container with an NVIDIA GPU.
set -ex
sed -i '/^NoExtract.*doc/s/^/#/' /etc/pacman.conf
grep -q DisableSandbox /etc/pacman.conf || sed -i 's/^\[options\]/[options]\nDisableSandbox/' /etc/pacman.conf
pacman -Syu --noconfirm --needed sway python python-pip jq git base-devel clang pkgconf fontconfig freetype2 \
  sqlite vulkan-icd-loader vulkan-tools libglvnd libxkbcommon libxkbcommon-x11 wayland wayland-protocols \
  ghostscript poppler qpdf ttf-dejavu rustup grim procps-ng libx11 libxcb libxcursor libxi libxrandr
echo /usr/lib/x86_64-linux-gnu > /etc/ld.so.conf.d/zz-nvidia.conf
ldconfig
mkdir -p /usr/lib/gbm && ln -sf /usr/lib/x86_64-linux-gnu/gbm/nvidia-drm_gbm.so /usr/lib/gbm/
python -m venv /root/venv && /root/venv/bin/pip install -q pywayland
rustup toolchain install nightly-2026-11-23 --profile minimal
rustup default nightly-2026-11-23
[ -d /root/pdvim ] || git clone -q https://github.com/djmbritt/pdvim /root/pdvim
cd /root/pdvim
[ -d /root/iced ] || git worktree add -q --detach /root/iced eb9d9221c4b7
[ -d /root/rune ] || git worktree add -q --detach /root/rune eee862574660
[ -d /root/gpui ] || git worktree add -q --detach /root/gpui 5edd595358d2
mkdir -p /root/docs && cd /root/docs
g=/usr/share/doc/ghostscript
cp /root/pdvim/fuzz/seeds/pdf/text.pdf small.pdf
cp $g/Ghostscript.pdf manual.pdf
cp $g/GS9_Color_Management.pdf pictures.pdf
pdfunite manual.pdf manual.pdf manual.pdf manual.pdf long.pdf
md5sum *.pdf; ls -l
echo SETUP-DONE
