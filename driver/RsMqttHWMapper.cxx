#include "RsMqttHWMapper.hxx"
#include "RsMqttConnections.hxx"
#include "RsMqttTrans.hxx"

#include <DpElement.hxx>
#include <DynVar.hxx>
#include <ErrHdl.hxx>
#include <HWObject.hxx>
#include <Manager.hxx>
#include <PVSSMacros.hxx>

#include <string>

static void addrError(const CharString &text)
{
  ErrHdl::error(ErrClass::PRIO_SEVERE, ErrClass::ERR_PARAM, ErrClass::UNEXPECTEDSTATE,
                "RsMqttHWMapper", "addDpPa", text);
}

// dyn_string, dyn_int, dyn_float, ... DPEs get a dyn transformation
static bool isDynElement(const DpIdentifier &dpId)
{
  DpElementType et;
  if ( !Manager::getElementType(dpId, et) )
    return false;
  VariableType vt = DpElement::getVariableType(et);
  return vt != NOTYPE_VAR && DynVar::getItemType(vt) != NOTYPE_VAR;
}

static bool isInput(const PeriphAddr *confPtr)
{
  return !confPtr->isOnlyOutput() && !confPtr->isAlert();
}

//--------------------------------------------------------------------------------

PVSSboolean RsMqttHWMapper::addDpPa(DpIdentifier &dpId, PeriphAddr *confPtr)
{
  const std::string name((const char *) confPtr->getName());
  DEBUG_DRV_USR1("addDpPa " << name.c_str() << " datatype " << (int) confPtr->getTransformationType());

  if ( !RsMqttTrans::isSupported(confPtr->getTransformationType()) )
  {
    addrError(CharString("address '") + name.c_str() + "': unsupported transformation type " +
              CharString((int) confPtr->getTransformationType()) + " (use 1000..1008)");
    return addFailed(dpId, confPtr, HWMapDpPa::TransformationError);
  }
  bool dyn = isDynElement(dpId);  // every data type works for dyn elements too
  confPtr->setTransform(new RsMqttTrans(confPtr->getTransformationType(), dyn));

  RsMqttAddress addr;
  std::string err;
  if ( !RsMqttAddress::parse(name, addr, err) )
  {
    addrError(CharString("address '") + name.c_str() + "': " + err.c_str());
    return addFailed(dpId, confPtr, HWMapDpPa::AddressError);
  }
  addr.dyn = dyn;
  // DPEs with the same address string share its HW object and JSON handling
  if ( const RsMqttAddress *existing = RsMqttConnections::instance().parsed(name) )
    if ( existing->dyn != dyn )
    {
      ErrHdl::error(ErrClass::PRIO_WARNING, ErrClass::ERR_PARAM, ErrClass::UNEXPECTEDSTATE, "RsMqttHWMapper", "addDpPa",
                    CharString("address '") + name.c_str() + "' is used by dyn and non-dyn elements; "
                    "JSON is handled as for the first one - give them different addresses");
      addr.dyn = existing->dyn;
    }

  // The connection may not be configured yet (broker DPs arrive later);
  // addAddress() then creates a placeholder.
  RsMqttConnections &conns = RsMqttConnections::instance();

  bool input = isInput(confPtr);
  bool spbCommand = addr.sparkplug && !addr.spbOnline;  // writes go out as NCMD / DCMD
  if ( !input && !spbCommand && (addr.isState || RsMqttAddress::isWildcardFilter(addr.topic)) )
  {
    addrError(CharString("address '") + name.c_str() + "': cannot publish to a topic filter, $state or ;online");
    return addFailed(dpId, confPtr, HWMapDpPa::AddressError);
  }

  // refused by the router (logged there), e.g. colliding merge paths
  RsMqttConnections::Added added = conns.addAddress(name, addr, input);
  if ( added == RsMqttConnections::Added::Error )
    return addFailed(dpId, confPtr, HWMapDpPa::AddressError);

  if ( !TreeHWMapper::addDpPa(dpId, confPtr, HWMapDpPa::getInitialError(confPtr)) )
  {
    conns.removeAddress(name, addr, input);
    return PVSS_FALSE;
  }
  uncounted.erase(dpId);

  if ( added == RsMqttConnections::Added::New )
  {
    // first DPE with this address: create its HWObject
    HWObject *hwObj = new HWObject;
    hwObj->setConnectionId(confPtr->getConnectionId());
    hwObj->setAddress(name.c_str());
    hwObj->setType(confPtr->getTransform()->isA());
    hwObj->setDlen(confPtr->getTransform()->itemSize());
    addHWObject(hwObj);
  }
  return PVSS_TRUE;
}

PVSSboolean RsMqttHWMapper::addFailed(DpIdentifier &dpId, PeriphAddr *confPtr, HWMapDpPa::e_AddressErrors error)
{
  if ( !TreeHWMapper::addDpPa(dpId, confPtr, error) )
    return PVSS_FALSE;
  uncounted.insert(dpId);
  return PVSS_TRUE;
}

//--------------------------------------------------------------------------------

PVSSboolean RsMqttHWMapper::clrDpPa(DpIdentifier &dpId, PeriphAddr *confPtr)
{
  const std::string name((const char *) confPtr->getName());
  DEBUG_DRV_USR1("clrDpPa " << name.c_str());

  RsMqttConnections &conns = RsMqttConnections::instance();
  // a config registered with an error holds no reference to its address
  if ( uncounted.erase(dpId) )
    return TreeHWMapper::clrDpPa(dpId, confPtr);

  if ( const RsMqttAddress *parsed = conns.parsed(name) )
  {
    RsMqttAddress addr = *parsed;  // copy: removeAddress may erase it
    if ( conns.removeAddress(name, addr, isInput(confPtr)) )
    {
      HWObject adrObj;
      adrObj.setAddress(name.c_str());
      if ( HWObject *hwObj = findHWAddr(&adrObj) )
      {
        clrHWObject(hwObj);
        delete hwObj;
      }
    }
  }

  return TreeHWMapper::clrDpPa(dpId, confPtr);
}
