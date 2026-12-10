#!/bin/bash
# Health check of the rsmqtt test image: healthy once the project has started
# completely:
# - the datapoints exist (left / single server),
# - the data manager has started WCCILdatabg ([data] waitTimeForBGStart,
#   default 60 s after the start; before that the active server answers a
#   recovery request of the other server with NACK),
# - every manager with start mode "always" runs, as the PMON reports it
#   (MGRLIST:STATI on the pmon port, lines "state;pid;startMode;startTime;num",
#   state 2 = running, startMode 2 = always).

[ -f "$OAPROJ/data/rsmqtt/.docker-init-done" ] || exit 1
pidof WCCILdatabg > /dev/null || exit 1

exec 3<>/dev/tcp/127.0.0.1/${PMON_PORT:-4999} || exit 1
printf '##MGRLIST:STATI\n' >&3

n=0
while IFS= read -r -t 5 line <&3; do
  case "$line" in
    LIST:*) continue ;;
    ";"*) break ;;
  esac
  IFS=';' read -r state pid mode rest <<< "$line"
  [ -z "$mode" ] && continue      # trailing "2 MONITOR_MODE ..." line
  if [ "${mode// /}" = "2" ]; then
    n=$((n + 1))
    [ "${state// /}" = "2" ] || exit 1
  fi
done
[ $n -gt 0 ]
