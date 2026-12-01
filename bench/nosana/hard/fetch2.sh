#!/bin/bash
# Every 5 minutes: for each rerun deployment, say when its job is placed and
# when it ends; on its end, take the RESULTS block out of the job's log and
# unpack it into r2/NAME. Ends when every job has ended.
S=$(cd $(dirname $0) && pwd); H="Authorization: Bearer $NOSANA_API_KEY"
declare -A seen
while true; do
  left=0
  while read -r d name; do
    j=$(curl -s -H "$H" "https://api.nosana.com/deployments/$d/jobs" | jq -r '.jobs[0] | "\(.job) \(.state) \(.node)"' 2>/dev/null)
    set -- $j; job=$1 state=$2 node=$3
    [ -z "$job" ] || [ "$job" = null ] && { left=$((left+1)); continue; }
    if [ -z "${seen[$name-placed]}" ]; then
      seen[$name-placed]=1
      echo "$(date -u +%T) $name placed: $(curl -s -H "$H" https://api.nosana.com/nodes/$node/metrics | jq -r '"\(.metrics.cpu.cpu_model), \(.metrics.cpu.logical_cores) threads, \(.metrics.ram_gb) GB"')"
    fi
    case $state in
      COMPLETED|STOPPED)
        if [ -z "${seen[$name-done]}" ]; then
          seen[$name-done]=1
          curl -s -H "$H" "https://api.nosana.com/deployments/$d/jobs/$job" > $S/r2/$name.job.json
          jq -r '[.jobResult.opStates[]?.logs[]?.log] | join("\n")' $S/r2/$name.job.json | tr -d '\r' > $S/r2/$name.log
          mkdir -p $S/r2/$name
          sed -n '/^RESULTS-BEGIN/,/^RESULTS-END/p' $S/r2/$name.log | sed '1d;$d' | base64 -d -i > $S/r2/$name.tgz 2>/dev/null
          if tar xzf $S/r2/$name.tgz -C $S/r2/$name 2>/dev/null; then r="results saved"; else r="NO RESULTS (log $(wc -c < $S/r2/$name.log) bytes)"; fi
          echo "$(date -u +%T) $name ended $state: $(grep -E 'STATUS .*(FINISH|CHUNK|MUTANTS-EXIT|FAIL|MISMATCH)' $S/r2/$name.log | sed 's/STATUS //' | tr '\n' ';') $r"
        fi ;;
      *) left=$((left+1)) ;;
    esac
  done < <(jq -r '"\(.id) \(.name)"' $S/r2-deployments.jsonl)
  [ $left = 0 ] && { echo ALL-ENDED; exit 0; }
  sleep 300
done
