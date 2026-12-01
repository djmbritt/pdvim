#!/bin/bash
# Every 3 minutes, for each running rerun job without results here yet:
# when /root/results.final.tgz /root/results.tgz exists, download it over SSH into r2/NAME.ssh/.
S=$(cd $(dirname $0) && pwd); H="Authorization: Bearer $NOSANA_API_KEY"
while true; do
  pending=0
  while read -r d name; do
    [ -f $S/r2/$name.ssh.tgz ] && continue
    set -- $(curl -s -H "$H" "https://api.nosana.com/deployments/$d/jobs" | jq -r '.jobs[0] | "\(.job) \(.state)"')
    [ "$2" = RUNNING ] || { [ "$2" = COMPLETED ] || [ "$2" = STOPPED ] || pending=$((pending+1)); continue; }
    pending=$((pending+1))
    WAITS=120 $S/../r $1 'grep -q FINISH /root/out/status 2>/dev/null && base64 -w 76 /root/results.tgz' > $S/r2/$name.ssh.b64 2>/dev/null
    if [ -s $S/r2/$name.ssh.b64 ] && base64 -d -i $S/r2/$name.ssh.b64 > $S/r2/$name.ssh.tgz.new 2>/dev/null && tar tzf $S/r2/$name.ssh.tgz.new > /dev/null 2>&1; then
      mv $S/r2/$name.ssh.tgz.new $S/r2/$name.ssh.tgz; mkdir -p $S/r2/$name.ssh; tar xzf $S/r2/$name.ssh.tgz -C $S/r2/$name.ssh
      echo "$(date -u +%T) $name: results downloaded over SSH ($(stat -c %s $S/r2/$name.ssh.tgz) bytes)"
    fi
  done < <(jq -r '"\(.id) \(.name)"' $S/r2-deployments.jsonl)
  [ $pending = 0 ] && { echo GRAB-DONE; exit 0; }
  sleep 180
done
