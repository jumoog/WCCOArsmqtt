#ifndef RSMQTT_HWMAPPER_HXX
#define RSMQTT_HWMAPPER_HXX

#include <TreeHWMapper.hxx>

#include <set>

class RsMqttHWMapper : public TreeHWMapper
{
  public:
    PVSSboolean addDpPa(DpIdentifier &dpId, PeriphAddr *confPtr) override;
    PVSSboolean clrDpPa(DpIdentifier &dpId, PeriphAddr *confPtr) override;

  private:
    /// Registers a config with an error. It is not counted in
    /// RsMqttConnections, so clrDpPa must not release its address there
    /// (another DPE may use the same address string).
    PVSSboolean addFailed(DpIdentifier &dpId, PeriphAddr *confPtr, HWMapDpPa::e_AddressErrors error);

    std::set<DpIdentifier> uncounted;
};

#endif
