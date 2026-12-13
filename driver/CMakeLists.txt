cmake_minimum_required(VERSION 3.21.1)

# The generic WinCC OA driver parts (C++ core, CMake functions, the wccoars
# crate): the WCCOArsDriver repository, checked out next to this one.
# Its module checks API_ROOT and includes the API's CMakeDefines.txt.
set(WCCOARS_ROOT ${CMAKE_CURRENT_SOURCE_DIR}/../../WCCOArsDriver CACHE PATH "WCCOArsDriver repository (generic WinCC OA driver parts)")
if ( NOT EXISTS "${WCCOARS_ROOT}/cmake/WCCOArsDriver.cmake" )
  message(FATAL_ERROR "WCCOARS_ROOT='${WCCOARS_ROOT}' is no WCCOArsDriver checkout (clone it next to this repository or set WCCOARS_ROOT)")
endif()
include(${WCCOARS_ROOT}/cmake/WCCOArsDriver.cmake)

project(RsMqttDrv)

set(TARGET WCCOArsmqtt)

# ----------------------------------------------------------------------------
# rsmqtt (Rust) - built with cargo, linked statically
#
# rsmqtt_wincc.lib (crates/rsmqtt-wincc) holds the driver logic that needs no
# WinCC OA API (address syntax, Sparkplug B, settings, routing), the rsmqtt
# client ABI and the wccoars ABI (JSON, redundancy names, payload values):
# one Rust library, as two would bring the Rust standard library into the
# executable twice.

set(RSMQTT_ROOT ${CMAKE_CURRENT_SOURCE_DIR}/.. CACHE PATH "root of the rsmqtt cargo workspace")

wccoars_cargo_staticlib(rsmqtt
  WORKSPACE ${RSMQTT_ROOT}
  PACKAGE   rsmqtt-wincc
  LIB       rsmqtt_wincc
  INCLUDE   ${RSMQTT_ROOT}/crates/rsmqtt/include ${RSMQTT_ROOT}/crates/rsmqtt-wincc/include
)

# ----------------------------------------------------------------------------

set(SOURCES
  RsMqttBrokerDp.cxx
  RsMqttConnections.cxx
  RsMqttDrv.cxx
  RsMqttHWMapper.cxx
  RsMqttHWService.cxx
  RsMqttMain.cxx
  RsMqttResources.cxx
  RsMqttService.cxx
)

if ( WIN32 )
  set(SOURCES ${SOURCES} VersInfo.rc)
endif()

# add_driver() with the wccoars C++ core (cpp/: passwords encrypted with
# _DriverSecurity.PublicKey, redundancy host, payload Transformation, MSA
# service helpers) and the libcrypto DrvSecurity needs (WCCOARS_SYSTEM_OPENSSL=ON:
# find_package(OpenSSL) instead of the installation's)
wccoars_add_driver(${TARGET} RUST rsmqtt SOURCES ${SOURCES})
