#!/bin/bash
# A headless sway rendering on the GPU, with the virtual keyboard.
set -e
export XDG_RUNTIME_DIR=/run/user/0
mkdir -p $XDG_RUNTIME_DIR && chmod 700 $XDG_RUNTIME_DIR
setcap -r /usr/bin/sway 2>/dev/null || true
rm -rf /root/proto
/root/venv/bin/python -m pywayland.scanner -i /usr/share/wayland/wayland.xml /root/h/vk.xml -o /root/proto
install -m755 /root/h/hyprctl /usr/local/bin/hyprctl
cat > /root/sway.conf <<CONF
output HEADLESS-1 mode 1920x1080@60Hz position 0 0
default_border none
default_floating_border none
focus_follows_mouse no
xwayland disable
for_window [app_id=".*"] floating enable, resize set width 1000 px height 750 px, move position center
for_window [title=".*"] floating enable, resize set width 1000 px height 750 px, move position center
CONF
pkill -x sway || true; pkill -f vkbd.p[y] || true; sleep 1
rm -f $XDG_RUNTIME_DIR/sway.sock $XDG_RUNTIME_DIR/keys $XDG_RUNTIME_DIR/wayland-*
SWAYSOCK=$XDG_RUNTIME_DIR/sway.sock WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=gles2 \
  WLR_RENDER_DRM_DEVICE=/dev/dri/renderD128 setsid nohup sway --unsupported-gpu -d -c /root/sway.conf > /root/sway.log 2>&1 &
sleep 3
export WAYLAND_DISPLAY=$(basename $(ls $XDG_RUNTIME_DIR/wayland-? | head -1))
echo "export XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR WAYLAND_DISPLAY=$WAYLAND_DISPLAY SWAYSOCK=$XDG_RUNTIME_DIR/sway.sock" > /root/display.env
setsid nohup /root/venv/bin/python /root/h/vkbd.py > /root/vkbd.log 2>&1 &
sleep 2
. /root/display.env
swaymsg -t get_outputs | jq -c '.[] | {name, current_mode, scale}'
swaymsg -t get_inputs | jq -c '.[] | {name, type}'
grep -iE 'GL (vendor|renderer)|Using EGL|\[ERROR\]' /root/sway.log | head; cat /root/vkbd.log
