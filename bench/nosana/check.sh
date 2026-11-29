. /root/display.env
rm -f /root/shot-*.png
for t in iced rune gpui; do
  s=/root/scratch/check-$t; rm -rf $s; mkdir -p $s/{config/pdvim,data,cache,state}; cp /root/h/config.toml $s/config/pdvim/
  XDG_CONFIG_HOME=$s/config XDG_DATA_HOME=$s/data XDG_CACHE_HOME=$s/cache XDG_STATE_HOME=$s/state RUNE_GPU_LOG=1 setsid /root/bin/$t /root/docs/manual.pdf > $s/log 2>&1 < /dev/null &
  sleep 4
  for i in 1 2 3 4 5; do hyprctl dispatch 'hl.dsp.send_shortcut({ mods = "CTRL", key = "f", window = "x" })'; sleep 0.2; done
  sleep 1
  grim -s 0.4 /root/shot-$t.png
  pid=$(pgrep -f "^/root/bin/$t ")
  echo "== $t pid=$pid"; nvidia-smi | grep -E 'root/bin|sway' | tr -s ' '
  grep -oE 'libnvidia-glcore|libGLX_nvidia|libvulkan|libEGL_nvidia|libgallium' /proc/$pid/maps | sort -u | tr '\n' ' '; echo
  swaymsg -t get_tree | jq -c '.. | objects | select(.pid? != null) | {name, rect: .window_rect, focused}'
  head -5 $s/log
  kill $pid; sleep 1
done
