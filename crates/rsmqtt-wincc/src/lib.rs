//! WinCC OA driver logic of rsmqtt, independent of the WinCC OA API:
//! the address syntax ([`address`]), the Sparkplug B host application
//! ([`sparkplug`]), the settings of a broker connection ([`settings`]) and
//! its addresses and message routing ([`router`]) and the state file of the
//! MSA service ([`service`]).
//! The driver (C++, ComDrv) calls them through the C ABI in [`ffi`]
//! (`include/rsmqtt_wincc.h`, C++ wrapper `include/rsmqtt_wincc.hpp`).
//!
//! The generic WinCC OA parts (JSON paths, redundancy names, payload values,
//! the C ABI helpers) are the `wccoars` crate of the WCCOArsDriver repository.
//!
//! The static library also carries the C ABIs of the rsmqtt client and of
//! wccoars, so the driver links one Rust library.

// the rsmqtt and wccoars C ABIs go into this static library
extern crate rsmqtt;
extern crate wccoars;

pub mod address;
pub mod sparkplug;
pub mod settings;
pub mod router;
pub mod service;
pub mod ffi;
