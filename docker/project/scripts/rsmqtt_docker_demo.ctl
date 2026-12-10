// rsmqtt_docker_demo.ctl - example datapoints for the Docker test project, run
// by docker/rsmqtt-entrypoint.sh after rsmqtt_docker_init.ctl (and by hand:
// WCCOActrl -num 98 rsmqtt_docker_demo.ctl). Creates the type RsMqttDemo and
// the datapoints MqttDemo_Line1 / MqttDemo_Line2 with addresses on the broker
// "plant"; the compose service "simulator" (docker/demo/simulate.sh) publishes
// their inputs. Existing datapoints only get their addresses again.
//
// data/rsmqtt/docker-init.txt (written by the entrypoint): driver number first.

#uses "rsmqtt"

const string DEMO_TYPE = "RsMqttDemo";

int createType()
{
  if ( dynContains(dpTypes(), DEMO_TYPE) )
    return 0;
  dyn_dyn_string names;
  dyn_dyn_int types;
  names[1]  = makeDynString(DEMO_TYPE);          types[1]  = makeDynInt(DPEL_STRUCT);
  names[2]  = makeDynString("", "temp");         types[2]  = makeDynInt(0, DPEL_FLOAT);
  names[3]  = makeDynString("", "setpoint");     types[3]  = makeDynInt(0, DPEL_FLOAT);
  names[4]  = makeDynString("", "pump");         types[4]  = makeDynInt(0, DPEL_STRUCT);
  names[5]  = makeDynString("", "", "speed");    types[5]  = makeDynInt(0, 0, DPEL_FLOAT);
  names[6]  = makeDynString("", "", "running");  types[6]  = makeDynInt(0, 0, DPEL_BOOL);
  names[7]  = makeDynString("", "", "mode");     types[7]  = makeDynInt(0, 0, DPEL_STRING);
  names[8]  = makeDynString("", "history");      types[8]  = makeDynInt(0, DPEL_DYN_FLOAT);
  names[9]  = makeDynString("", "status");       types[9]  = makeDynInt(0, DPEL_STRUCT);
  names[10] = makeDynString("", "", "text");     types[10] = makeDynInt(0, 0, DPEL_STRING);
  names[11] = makeDynString("", "", "alarm");    types[11] = makeDynInt(0, 0, DPEL_BOOL);
  names[12] = makeDynString("", "online");       types[12] = makeDynInt(0, DPEL_BOOL);
  int rc = dpTypeCreate(names, types);
  // known a moment later
  for (int i = 0; rc == 0 && i < 50 && !dynContains(dpTypes(), DEMO_TYPE); i++)
    delay(0, 100);
  if ( rc != 0 || !dynContains(dpTypes(), DEMO_TYPE) )
  {
    DebugTN("rsmqtt_docker_demo: cannot create the type " + DEMO_TYPE, getLastError());
    return -1;
  }
  return 0;
}

int createLine(string dp, string topic, int drv)
{
  if ( !dpExists(dp) && dpCreate(dp, DEMO_TYPE) != 0 )
    return -1;
  // dpCreate returns before the DP is known everywhere
  for (int i = 0; i < 50 && !dpExists(dp); i++)
    delay(0, 100);

  string t = "plant:" + topic;
  int rc = 0;
  rc += rsmqttSetAddress(dp + ".temp",         t + "/temp",                          RSMQTT_FLOAT,  RSMQTT_IN,  drv);
  rc += rsmqttSetAddress(dp + ".setpoint",     t + "/setpoint;qos=1;retain",         RSMQTT_FLOAT,  RSMQTT_OUT, drv);
  rc += rsmqttSetAddress(dp + ".pump.speed",   t + "/pump;json=speed;ts=time",       RSMQTT_FLOAT,  RSMQTT_IN,  drv);
  rc += rsmqttSetAddress(dp + ".pump.running", t + "/pump;json=running",             RSMQTT_BOOL,   RSMQTT_IN,  drv);
  rc += rsmqttSetAddress(dp + ".pump.mode",    t + "/pump;json=mode",                RSMQTT_STRING, RSMQTT_IN,  drv);
  rc += rsmqttSetAddress(dp + ".history",      t + "/history",                       RSMQTT_FLOAT,  RSMQTT_IN,  drv);
  rc += rsmqttSetAddress(dp + ".status.text",  t + "/status;json=text;merge",        RSMQTT_STRING, RSMQTT_OUT, drv);
  rc += rsmqttSetAddress(dp + ".status.alarm", t + "/status;json=alarm;ts=time;merge", RSMQTT_BOOL, RSMQTT_OUT, drv);
  rc += rsmqttSetAddress(dp + ".online",       "plant:$state",                       RSMQTT_BOOL,   RSMQTT_IN,  drv);
  return rc == 0 ? 0 : -1;
}

main()
{
  string text;
  int drv = 3;
  string init = getPath(DATA_REL_PATH, "rsmqtt/docker-init.txt");
  if ( init != "" && fileToString(init, text) )
    drv = (int) strsplit(text, "\n")[1];

  int rc = createType();
  if ( rc == 0 )
    rc = createLine("MqttDemo_Line1", "demo/line1", drv);
  if ( rc == 0 )
    rc = createLine("MqttDemo_Line2", "demo/line2", drv);
  if ( rc == 0 )
  {
    // starting values: the simulator follows the setpoints
    dpSetWait("MqttDemo_Line1.setpoint", 55.0, "MqttDemo_Line2.setpoint", 70.0,
              "MqttDemo_Line1.status.text", "line 1 running", "MqttDemo_Line2.status.text", "line 2 running");
  }

  DebugTN("rsmqtt_docker_demo: " + DEMO_TYPE + ", MqttDemo_Line1/2 on driver " + drv, rc == 0 ? "OK" : "FAILED");
  exit(rc == 0 ? 0 : 1);
}
