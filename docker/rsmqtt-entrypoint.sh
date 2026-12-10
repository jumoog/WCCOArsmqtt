#!/bin/bash
# Entrypoint of the rsmqtt test image (docker/Dockerfile).
#
# Like the vendor's docker-entrypoint.sh: starts CodeMeter (with the license
# servers from LICENSESERVER, comma separated) and the PMON, and stops both
# gracefully on SIGTERM so a license goes back to the license server.
#
# On the first start with an empty $OAPROJ it creates the test project from
# DemoApplication_3.21: sub project /opt/rsmqtt/project (driver/project of the
# repository), driver WCCOArsmqtt -num 3, rsmqtt DPTs, broker "plant" ->
# tcp://broker:1883 (RSMQTT_BROKER_URI).
#
# Environment:
#   LICENSESERVER        CodeMeter license server(s), comma separated
#   RSMQTT_LICENSE       serial number of the license container to use
#                        (useCMContainerSerialNumber, e.g. "130-1234567890");
#                        empty: the first one with an event manager license
#   MCP_API_TOKEN        starts the WinCC OA MCP server (node manager
#                        mcpWinCCOA/index_http.js, port MCP_HTTP_PORT); only
#                        when the project is created
#   RSMQTT_ULC_ARGS      starts the HTTP server for ULC UX, value = UI start
#                        parameters ([httpServer] uiArguments, e.g. "-m gedi");
#                        only when the project is created
#   RSMQTT_REDU_HOSTS    redundant project: "left$right" (host names of the
#                        left and the right server, as data/event entries).
#                        Only the left server creates the datapoints; the
#                        right one gets them from the left server's database.

trap stop SIGTERM SIGINT

TEMPLATE=/opt/rsmqtt/DemoApplication_3.21
SUBPROJ=/opt/rsmqtt/project
CONFIG="$OAPROJ/config/config"
MARKER="$OAPROJ/data/rsmqtt/.docker-init-done"
DRV_NUM=${RSMQTT_DRIVER_NUM:-3}
BROKER_URI=${RSMQTT_BROKER_URI:-tcp://broker:1883}
REDU_HOSTS=${RSMQTT_REDU_HOSTS:-}

codeMeterPid=-1
pmonPid=-1
stopping=0

# right server of a redundant pair: does not create datapoints
isRight()
{
  [ -n "$REDU_HOSTS" ] && [ "$(hostname)" != "${REDU_HOSTS%%\$*}" ]
}

createProject()
{
  echo "rsmqtt: creating the test project in $OAPROJ from $TEMPLATE"
  mkdir -p "$OAPROJ"
  cp -a "$TEMPLATE/." "$OAPROJ/"

  # the packaged config carries Windows paths; the sub project comes first,
  # the last proj_path is the project itself
  sed -i -e "s#^pvss_path *=.*#pvss_path = \"$OAINST\"#" \
         -e "s#^proj_path *=.*#proj_path = \"$SUBPROJ\"\nproj_path = \"$OAPROJ\"#" \
         "$CONFIG"
  cat >> "$CONFIG" <<CFG

[rsmqtt]
maxOutputQueueSize = 1000000
CFG

  # ULC UX: HTTP server (webclient_http.ctl, [webClient] httpsPort 8443 of the
  # DemoApplication); every browser tab gets a UI manager started with
  # [httpServer] uiArguments. The passive server's HTTP server redirects to the
  # active one's host name (unknown to the host browser) unless
  # redirectToActiveHost = 0 (not in CFG_DOKU, read by CtrlHTTP).
  if [ -n "$RSMQTT_ULC_ARGS" ]; then
    cat >> "$CONFIG" <<CFG

[httpServer]
redirectToActiveHost = 0
uiArguments = "$RSMQTT_ULC_ARGS"
CFG
  fi

  # Redundancy as the project administration sets it up (pa.ctl,
  # paSetReduOptions): data/event list both hosts, WCCILredu and WCCILsplit
  # after the CTRL manager of pvss_scripts.lst. The rsmqtt config.redu is read
  # from the sub project (WinCC OA reads it from every project path).
  local redu=""
  if [ -n "$REDU_HOSTS" ]; then
    echo "rsmqtt: redundant project, hosts $REDU_HOSTS (this is $(hostname))"
    sed -i "/^proj_version/a data = \"$REDU_HOSTS\"\nevent = \"$REDU_HOSTS\"" "$CONFIG"
    redu="WCCILredu        | always |      30 |        3 |        1 |
WCCILsplit       | always |      30 |        3 |        1 |"
  fi

  # only what the driver tests need: no UI, simulation, reporting or archives
  {
    cat <<PROGS
version 1

auth "" ""
#Manager         | Start  | SecKill | Restart# | ResetMin | Options
WCCILpmon        | manual |      30 |        3 |        1 |
WCCILdata        | always |      30 |        3 |        1 |
WCCILevent       | always |      30 |        3 |        1 |
WCCILproxy       | always |      30 |        2 |        2 |
WCCOActrl        | always |      30 |        3 |        1 |-num 1 -f pvss_scripts.lst
PROGS
    [ -n "$redu" ] && echo "$redu"
    # WinCC OA MCP server (sub project javascript/mcpWinCCOA), settings from
    # the environment (MCP_API_TOKEN, MCP_HTTP_PORT, TOOLS, ...)
    [ -n "$RSMQTT_ULC_ARGS" ] && echo "WCCOActrl        | always |      30 |        3 |        1 |-num 5 webclient_http.ctl"
    [ -n "$MCP_API_TOKEN" ] && echo "node             | always |      30 |        3 |        1 |mcpWinCCOA/index_http.js"
    cat <<PROGS
WCCOArsmqtt      | always |      30 |        3 |        1 |-num $DRV_NUM
WCCOActrl        | manual |      30 |        3 |        1 |-num 97 tests/service_demo.ctl
PROGS
  } > "$OAPROJ/config/progs"
  mkdir -p "$OAPROJ/data/rsmqtt"
}

# [general] useCMContainerSerialNumber from RSMQTT_LICENSE (on every start, so
# the license can be changed in the compose file)
setLicense()
{
  sed -i '/^useCMContainerSerialNumber/d' "$CONFIG"
  if [ -n "$RSMQTT_LICENSE" ]; then
    echo "rsmqtt: license container $RSMQTT_LICENSE"
    sed -i "/^proj_version/a useCMContainerSerialNumber = \"$RSMQTT_LICENSE\"" "$CONFIG"
  fi
}

# First start (left / single server): imports the DPTs and creates the driver
# DP and the broker (with their "_2" twins in a redundant project), then stops
# the project again. The event manager sets up the copyDpType / fwdDpType
# entries of config.redu only at startup, for types that exist then; started
# again, it copies every later change of the broker configuration to the twins.
# The rsmqtt panels and scripts of the sub project, copied into the project on
# every start: GEDI shows only the project's own files. The image's version
# wins, so a rebuilt image updates them (changes made in GEDI are overwritten).
copyProjectFiles()
{
  cp -r "$SUBPROJ/panels" "$SUBPROJ/scripts" "$OAPROJ/"
}

initDatapoints()
{
  for i in $(seq 120); do
    (exec 3<>/dev/tcp/127.0.0.1/4998) 2>/dev/null && break
    sleep 1
  done
  sleep 3
  echo "rsmqtt: importing the rsmqtt datapoint types"
  "$OAINST/bin/WCCOAascii" -config "$CONFIG" -log +stdout -in "$SUBPROJ/dplist/rsmqtt_types.asc" || return 1
  # read by rsmqtt_docker_init.ctl
  printf '%s\n%s\n' "$DRV_NUM" "$BROKER_URI" > "$OAPROJ/data/rsmqtt/docker-init.txt"
  "$OAINST/bin/WCCOActrl" -config "$CONFIG" -num 98 -log +stdout rsmqtt_docker_init.ctl || return 1
  # example datapoints MqttDemo_Line1/2 (not fatal)
  "$OAINST/bin/WCCOActrl" -config "$CONFIG" -num 98 -log +stdout rsmqtt_docker_demo.ctl ||
    echo "rsmqtt: example datapoints not created"
  touch "$MARKER"
  echo "rsmqtt: datapoints ready"
}

startPmon()
{
  "$OAINST/bin/WCCILpmon" -config "$CONFIG" -log +stdout -autofreg &
  pmonPid=$!
  echo "rsmqtt: WCCILpmon PID $pmonPid, CodeMeter PID $codeMeterPid"
}

waitPmon()
{
  wait $pmonPid
  while ps -p $pmonPid > /dev/null; do sleep 1; done
}

start()
{
  [ -f "$CONFIG" ] || createProject
  setLicense
  copyProjectFiles

  sudo /usr/sbin/CodeMeterLin
  sleep 1
  codeMeterPid=$(pidof CodeMeterLin)

  if [ -n "$LICENSESERVER" ]; then
    echo "rsmqtt: CodeMeter license servers: $LICENSESERVER"
    sleep 2
    for cmls in $(IFS=','; echo $LICENSESERVER); do
      cmu --add-server "$cmls"
    done
    cmu --list-server
  fi

  if isRight; then
    touch "$MARKER"
  elif [ ! -f "$MARKER" ]; then
    startPmon
    if initDatapoints; then
      echo "rsmqtt: restarting the project (config.redu covers the new types)"
    else
      echo "rsmqtt: creating the datapoints failed, see the log; retried on the next start"
    fi
    kill -SIGTERM $pmonPid
    waitPmon
  fi

  [ "$stopping" = 1 ] || { startPmon; waitPmon; }

  echo "rsmqtt: stopping CodeMeter (PID $codeMeterPid)"
  sudo kill -SIGTERM $codeMeterPid
  while ps -p $codeMeterPid > /dev/null; do sleep 1; done
}

stop()
{
  stopping=1
  kill -SIGTERM $pmonPid
}

start
