#!/bin/sh
# Simulates two production lines for the example datapoints MqttDemo_Line1/2
# (docker/project/scripts/rsmqtt_docker_demo.ctl). Runs in the mosquitto image
# (busybox), every 2 s per line:
#   demo/lineN/temp      plain number, moves toward demo/lineN/setpoint
#   demo/lineN/pump      {"speed":..,"running":..,"mode":"auto|manual","time":"<ISO 8601>"}
#   demo/lineN/history   JSON array of the last 10 temperatures
# The setpoint is the retained value the WinCC OA output publishes.

BROKER=${BROKER:-broker}
STATE=/tmp/sim
mkdir -p "$STATE"

until mosquitto_pub -h "$BROKER" -t demo/sim/started -m "$(date -u +%FT%TZ)" 2>/dev/null; do
  sleep 2
done
echo "simulator: publishing demo/line1, demo/line2 on $BROKER"

rnd() {  # random number -1 .. 1
  echo "$(od -An -N2 -tu2 /dev/urandom)" | awk '{ printf "%.3f", $1 / 32767.5 - 1 }'
}

while true; do
  for n in 1 2; do
    base=demo/line$n
    sp=$(mosquitto_sub -h "$BROKER" -t "$base/setpoint" -C 1 -W 1 2>/dev/null)
    case "$sp" in ''|*[!0-9.-]*) sp=$((40 + 15 * n)) ;; esac
    temp=$(cat "$STATE/temp$n" 2>/dev/null || echo 20)
    temp=$(awk -v t="$temp" -v sp="$sp" -v r="$(rnd)" 'BEGIN { printf "%.2f", t + (sp - t) * 0.1 + r * 0.5 }')
    echo "$temp" > "$STATE/temp$n"

    running=$(awk -v t="$temp" -v sp="$sp" 'BEGIN { print (t < sp - 0.5) ? "true" : "false" }')
    speed=$(awk -v t="$temp" -v sp="$sp" -v r="$(rnd)" 'BEGIN { d = sp - t; s = d > 0.5 ? 400 + d * 60 + r * 20 : 0; if (s > 3000) s = 3000; printf "%.1f", s }')
    # manual for one minute out of five
    min=$(date +%M); min=${min#0}   # "08" is no octal number
    mode=auto; [ $((min % 5)) -eq 0 ] && mode=manual

    hist="$STATE/hist$n"
    echo "$temp" >> "$hist"
    tail -n 10 "$hist" > "$hist.tmp" && mv "$hist.tmp" "$hist"

    mosquitto_pub -h "$BROKER" -t "$base/temp" -m "$temp"
    mosquitto_pub -h "$BROKER" -t "$base/pump" \
      -m "{\"speed\":$speed,\"running\":$running,\"mode\":\"$mode\",\"time\":\"$(date -u +%FT%TZ)\"}"
    mosquitto_pub -h "$BROKER" -t "$base/history" -m "[$(paste -sd, "$hist")]"
  done
  sleep 2
done
