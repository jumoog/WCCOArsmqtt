// rsmqtt_docker_init.ctl - run once by docker/rsmqtt-entrypoint.sh after the
// rsmqtt DPTs were imported: creates _RsMqttDriver_<num> and the broker
// "plant" (unless it exists) and exits with 0 on success.
//
// In a redundant project the "_2" twins get the same values here: the event
// manager copies changes to them (config.redu, copyDpType) only for types that
// existed when it started, and these types were imported afterwards.
//
// data/rsmqtt/docker-init.txt (written by the entrypoint): driver number,
// broker URI, one per line.

#uses "rsmqtt"

// values of dp -> its "_2" twin (as rsmqttCreateTwin() does on creation)
int copyToTwin(string dp, string dpType)
{
  string twin = dp + "_2";
  if ( !dpExists(twin) )
    return 0;
  dyn_string dpes = dpNames(dp + ".**:_original.._value", dpType);
  dyn_anytype values;
  if ( dynlen(dpes) == 0 || dpGet(dpes, values) != 0 )
    return -1;
  for (int i = 1; i <= dynlen(dpes); i++)
    strreplace(dpes[i], dpSubStr(dp, DPSUB_DP) + ".", dpSubStr(twin, DPSUB_DP) + ".");
  return dpSetWait(dpes, values);
}

main()
{
  string text;
  if ( !fileToString(getPath(DATA_REL_PATH, "rsmqtt/docker-init.txt"), text) )
  {
    DebugTN("rsmqtt_docker_init: data/rsmqtt/docker-init.txt missing");
    exit(1);
  }
  dyn_string lines = strsplit(strrtrim(text, "\n"), "\n");
  int drv = (int) lines[1];
  string uri = dynlen(lines) >= 2 ? lines[2] : "tcp://broker:1883";

  int rc = 0;
  if ( dpExists(rsmqttBrokerDp("plant")) )
    rc = rsmqttAssignBroker("plant", drv);
  else
    rc = rsmqttCreateBroker("plant", drv, uri);

  if ( rc == 0 && isRedundant() )
  {
    rsmqttUpgradeToRedundant();
    if ( copyToTwin(rsmqttDriverDp(drv), "_RsMqttDriver") != 0 ||
         copyToTwin(rsmqttBrokerDp("plant"), "_RsMqttBroker") != 0 )
      rc = -1;
  }

  DebugTN("rsmqtt_docker_init: driver " + drv + ", broker plant -> " + uri, rc == 0 ? "OK" : "FAILED");
  exit(rc == 0 ? 0 : 1);
}
