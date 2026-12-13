// WCCOArsmqtt - WinCC OA MQTT driver based on the rsmqtt (Rust) library.

#include "RsMqttDrv.hxx"
#include "RsMqttResources.hxx"

#include <WccoarsMain.hxx>

int main(int argc, char **argv)
{
  // driver type on _DriverCommon.DT
  return wccoars::runDriver<RsMqttDrv, RsMqttResources>(argc, argv, "RSMQTT");
}
