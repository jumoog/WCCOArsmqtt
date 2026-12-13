# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

An MQTT driver for Siemens WinCC OA 3.21, written in Rust and C++. See README.md for the user-facing documentation (address syntax, options, Sparkplug B, redundancy, panels); it is the reference for behavior and is kept up to date with every change.

Three layers, each statically linked into the next, on top of the generic WinCC OA driver parts in the sibling repository `..\WCCOArsDriver` (crate `wccoars`, a Cargo path dependency of rsmqtt-wincc; C++ core `cpp/` and `cmake/WCCOArsDriver.cmake`, included by `driver/CMakeLists.txt` via `WCCOARS_ROOT`). Its own CLAUDE.md describes it. Code that any WinCC OA driver with Rust logic could use goes there, not here:

- Rust (`wccoars`, C ABI `include/wccoars.h` + `wccoars.hpp`, namespace `wccoars`): JSON paths, the one-pass `Extractor`, dyn items (`json.rs`), redundancy names (`redu.rs`), payload text → int / uint / float / bool (`values.rs`), base64, and the FFI helpers (`ffi.rs`: `guard`, `set_error`, `WccoarsBuf`, ...) that rsmqtt-wincc's C ABI uses: one error channel (`wccoars_last_error()`) and one buffer type (`wccoars_buf`) for both ABIs.
- C++ (`cpp/`, namespace `wccoars`): `WccoarsRedu` (host 1/2, `simulateHost`), `WccoarsSecret` (passwords via `DrvSecurity` / `CipherUtility`, OpenSSL stand-in headers), `WccoarsPayloadTrans` (the `Transformation` incl. dyn, types 1000–1008, `setMaxPayload`), `WccoarsHW` (`toDp`, `isDynElement`), `WccoarsService` (MSA global service, `activeOnly`), `WccoarsVars`, `WccoarsLog` (`ThreadLog` for library threads), `WccoarsTime`, `WccoarsMain` (`runDriver`).


1. `crates/rsmqtt` – MQTT client with a C ABI (`include/rsmqtt.h`) and a header-only C++ wrapper (`rsmqtt.hpp`), built on the pure-Rust Paho client (`paho-mqtt` 2.0 from the `eclipse-paho/paho.mqtt.rust` git repo, pinned to a `rev`; temporarily a commit of the fork `jumoog/paho.mqtt.rust` until eclipse-paho/paho.mqtt.rust#271 is merged). Poll based: operations return tokens, results/messages/connection changes go into a per-client queue drained with `poll()`; the library never calls into the host from its threads (fits WinCC OA's single-threaded manager loop), except the opt-in callbacks (notify, trace, MQTT v5 auth). Enhanced auth: SCRAM-SHA-1/256/512 built in (`scram.rs`, ring), base64 in `base64.rs` (the client stays free of WinCC OA code, so wccoars has its own copy).
2. `crates/rsmqtt-wincc` – all driver logic that needs no WinCC OA API, as a second C ABI (`include/rsmqtt_wincc.h` + `rsmqtt_wincc.hpp`, namespace `rsmqtt::wincc`): address syntax (`address.rs`), Sparkplug B host application (`sparkplug.rs`, protobuf types from `srad-types`), connection settings (`settings.rs`: broker DP / config file → rsmqtt options, default QoS, Sparkplug host ids; passwords are decrypted through a callback into the driver), message router (`router.rs`: per connection the addresses, subscriptions, `$state` addresses and the Sparkplug host; a message or connection change returns deliveries / publishes / warnings for the driver to carry out), the MSA service's state file (`service.rs`: its subscriptions survive a driver restart). It links `rsmqtt` and `wccoars` as rlibs, so `rsmqtt_wincc.lib` is the only Rust library in the driver (two Rust staticlibs would bring the Rust std in twice).
3. `driver/` – the WinCC OA ComDrv driver `WCCOArsmqtt` (C++). `RsMqttHWService` (work loop, carries out the router's outcomes as HWObjects, writes), `RsMqttConnections` (one `RsMqttConnection` per broker: its `Settings` and `Router`, client state, address index), `RsMqttHWMapper` (addresses → subscriptions, `wccoars::PayloadTrans` per address), `RsMqttBrokerDp` (`DrvIntDp` objects for `_RsMqtt_<broker>` / `_RsMqttDriver_<n>` DPs), `RsMqttResources` (config sections `[rsmqtt]` / `[rsmqtt_<num>]`; sets `PayloadTrans::setMaxPayload`), `RsMqttService` (MSA vRPC service `RsMqtt`: Subscribe/Receive long poll/Renew/Unsubscribe/Publish for `scripts/libs/rsmqttService.ctl`; its filters and the matching live in the router). The `RsMqttAddress/Sparkplug.hxx` headers forward to the Rust ABI.

`driver/project/` mirrors a WinCC OA project (CTRL libraries `scripts/libs/rsmqtt.ctl` and `rsmqttService.ctl`, `scripts/userPara.ctl`, `scripts/userDrivers.ctl`, PARA panels in `panels/para`, `dplist/*.asc`, `config/config.redu`). Brokers are DPs `_RsMqtt_<broker>` listed in `_RsMqttDriver_<n>.Brokers`; the driver re-creates the client when their `Config` changes.

## Commands

Windows (MSVC Rust target, VS with C++, CMake, WinCC OA 3.21 API). Use PowerShell syntax when giving commands to the user.

```powershell
cargo build --release -p rsmqtt-wincc          # both crates (driver CMake also runs this)
cargo test -p rsmqtt-wincc                      # driver logic, no broker needed
cargo test -p rsmqtt-wincc sparkplug::tests::host   # a single test
cargo clippy -p rsmqtt -p rsmqtt-wincc --all-targets -- -D warnings
cargo test --manifest-path ..\WCCOArsDriver\Cargo.toml        # wccoars (JSON, values, redu names); json_bench is there too
$env:API_ROOT = "C:\Program Files\Siemens\WinCC_OA\3.21\api"
cmake -S driver -B driver/build -G "Visual Studio 18 2026" -A x64
cmake --build driver/build --config RelWithDebInfo   # -> driver/build/RelWithDebInfo/WCCOArsmqtt.exe
cmake -S examples/cpp -B examples/cpp/build; cmake --build examples/cpp/build --config Release   # pubsub, wincc_test
python driver/tools/gen_panels.py               # regenerates both .pnl files
```

Broker tests (`crates/rsmqtt/tests/broker.rs`) run only with `RSMQTT_TEST_URI` set (plus optional `RSMQTT_TEST_WS_URI`, `RSMQTT_TEST_TLS_URI` + `RSMQTT_TEST_CA`, `RSMQTT_TEST_MTLS_URI` + `RSMQTT_TEST_CERTS` for `start-broker.ps1`'s mTLS port; the SCRAM tests need `RSMQTT_TEST_SCRAM_URI` / `_USER` / `_PASSWORD` and an EMQX container, see the README):

```powershell
docker run -d --name rsmqtt-mosq -p 18830:1883 -p 18831:9001 -v "${PWD}\tests\mosquitto.conf:/mosquitto/config/mosquitto.conf" eclipse-mosquitto:2
$env:RSMQTT_TEST_URI="tcp://localhost:18830"; $env:RSMQTT_TEST_WS_URI="ws://localhost:18831"; cargo test -p rsmqtt --lib --test broker
```

Linux test project in Docker (`docker/`, user-facing part in README "Test project in Docker"): `$env:OA_PACKAGES = "<folder with the .deb files>"; docker compose -f docker/compose.yaml up -d --build`; settings in git-ignored `docker/.env` (`LICENSESERVER=host.docker.internal` → host CodeMeter via `cmu --add-server`, `RSMQTT_LICENSE` → `useCMContainerSerialNumber`).
- Image: `Base`, `BaseServer`, `BaseUI`, `JavaScriptEnv`, node, CodeMeter; `APIcpp` only in the build stage; `DemoApplication_3.21` extracted from the `Applications` deb. The driver goes into the installation's `bin`; `driver/project` (+ `tests/winccoa` as `scripts/tests`, `docker/project`) is a sub project in the image; the entrypoint also copies its `panels` and `scripts` into the project on every start (GEDI shows only the project's own files), so a rebuild updates them and GEDI edits there are overwritten.
- `rsmqtt-entrypoint.sh` creates the project on first start: managers data, event, proxy, CTRL 1, `WCCOArsmqtt -num 3` (+ redu/split, MCP node, ULC CTRL 5, manual CTRL 97 `service_demo.ctl`), `maxOutputQueueSize = 1000000`; imports `rsmqtt_types.asc`, `rsmqtt_docker_init.ctl` creates broker `plant` → `tcp://broker:1883`. Health check: init marker, `WCCILdatabg` running, all "always" managers running (PMON `##MGRLIST:STATI` on 4999).
- Redundant pair `compose.redu.yaml`: the user calls host 1 / host 2 the left and right server (services `left` / `right`); each pinned to one license container (`LEFT_LICENSE` / `RIGHT_LICENSE`); redu config as `paSetReduOptions` writes it (`data`/`event = "left$right"`, `WCCILredu` + `WCCILsplit`), `config.redu` from the sub project only (a project copy duplicates the entries). Right starts only after left is healthy (`WCCILdatabg` starts 1–2 min after the project, the active server NACKs recovery until then). WinCC OA needs forward and reverse DNS for both names, hence fixed IPs + `extra_hosts`. The event manager applies `config.redu` copyDpType only to types that existed at its start: DPTs imported into a running redundant project need an event manager restart (the entrypoint restarts the left project once after its first-start import; the init script copies the broker values to the `_2` twins).
- MCP (`MCP_API_TOKEN` set): npm `@etm-professional-control/winccoa-mcp-server` as node manager (wants Node 24, runs on the packages' Node 22), left `127.0.0.1:3000/mcp`, right `:3001`; switchover = `dp-set` `_ReduManager_2.Command.ActiveSet` / `_ReduManager.Command.ActiveSet` = 1. Writes from managers on the passive server are discarded.
- ULC UX: `webclient_http.ctl` as CTRL 5, `https://localhost:9443/data/ulc/start.html` (left) / `:9444` (right), `[httpServer] uiArguments` from `ULC_UI_ARGUMENTS` (default `-m gedi -user root:`; GEDI works although the docs list it as unsupported in ULC UX). `[httpServer] redirectToActiveHost = 0` (undocumented, read by CtrlHTTP) stops the passive server redirecting to `https://left:8443`. Startup logs a harmless SEVERE about `_MSA_webuitokenprovider`.
- MSA in redundancy: `RsMqtt<num>` is a global service (`withGlobalService()` + `setServiceNameSuffix(<num>)`; MSA creates `_MSA_rsmqtt<num>`, type `_MSA`, or `_MSA_Redu` in a redundant project). MSA treats a driver as a non-redundant manager and then looks for `Info.PublicKey` (the `_MSA` layout), so `RsMqttService` overrides `ServiceOptions::isRedundantManager()`. Every call reaches the drivers of both servers and the client takes the first answer: the handlers are wrapped in `activeOnly()`, the passive driver neither answers nor acts. After a switchover `Receive` gets NotFound from the new driver and subscribes again. Tested with `service_demo.ctl` on the passive server across switchovers both ways: no tick twice or lost, QoS 2 complete (one count arrived one round late right after a switch). The earlier manager-specific variant needed the replica in the stub (`VrpcServiceHostingReplica` from `reduActive()`), else status 14.
- Example DPs: `rsmqtt_docker_demo.ctl` (run by the entrypoint after the init, idempotent; by hand `WCCOActrl -num 98 rsmqtt_docker_demo.ctl` on the active server) creates DPT `RsMqttDemo` and `MqttDemo_Line1/2` with addresses on `demo/lineN/...`; compose service `simulator` (mosquitto image, `docker/demo/simulate.sh`) publishes temp/pump/history and reads the retained setpoint. A manager on the passive server gets 0 from `dpTypeCreate` / `dpCreate` / `dpSet`, but nothing happens: run it on the active one.
- `option_tests.ctl` expects `start-broker.ps1` on localhost and Windows paths: not container-ready.

Live tests in WinCC OA: `tests/broker/start-broker.ps1` starts `rsmqtt-mosq-full` (ports 18840–18845, certs via `make-certs.sh`), `python tests/broker/netutil.py` provides proxies and a freezable forwarder. `tests/winccoa/option_tests.ctl` runs one group per call through `evalScript` from any CTRL manager (the README lists the groups; `<group>:keep` leaves the test DPs, honored only by `json`, `dyn` and `spb`). `tests/winccoa/redu_lib_tests.ctl` is appended to the library source and run with `evalScript` (see its header). `tests/broker/spb_edge.py` simulates a Sparkplug edge node.

## Working rules

- Panels are generated: edit `driver/tools/gen_panels.py` (record layouts copied from stock V14 panels, LANG entries need UTF-8 byte counts), never the `.pnl` files. GEDI rewrites panels when saving (it dropped the `$broker` dollar declaration), so don't save generated panels from GEDI.
- The WinCC OA project uses copies: after changing `driver/project/**` or the driver, copy `rsmqtt.ctl` / panels into the project and `WCCOArsmqtt.exe` into its `bin` (stop the driver manager first). A running UI manager keeps the CTRL library it loaded at startup.
- The driver runs unlicensed in demo mode and stops itself after 2 hours; restart the manager before live tests.
- CTRL pitfalls seen here: `file` is a type keyword (not a parameter name); no 64-bit integer literals (`(long) "..."`); `dpCopy` lives in `mp.ctl`; DPs named `*_2` are reserved for redundancy twins. WinCC OA clamps a source time older than the current value's time.
- `rsmqttT(de, en)` gives panel/state texts in the UI language; tests comparing texts must use it (the project language is `de_AT`).
- Deleting a broker DP while it is still listed in `Brokers` makes WinCC OA log warning 107 per element; unlist first, delete a second later (the driver releases its `DrvIntDp` on unlisting).
- `simulateReduHost = 1|2` in `[rsmqtt]` makes the driver act as a redundant host on a single system (tests only; see `host2_*` groups).
- Local paho development: a `[patch]` for the git URL in `.cargo/config.toml` (git-ignored), the URL that `crates/rsmqtt/Cargo.toml` names (the fork while it is pinned there; a patch for another URL is silently unused); never commit `Cargo.lock` while it is active (the paho entries lose their git source).
- Don't run stress tests (`crates/rsmqtt/tests/stress.rs`, `crates/rsmqtt/examples/stress.rs`) against public brokers; use random client ids in tests.
- WCCOArsDriver is a separate git repository: changes there are committed there. The Docker build gets it as the build context `wccoars` (default `../../WCCOArsDriver` from `docker/`).
- Files mix CRLF and LF; scripts that rewrite files keep the existing line endings. Python heredocs in Git Bash break on long CTRL code: write the script to a file first.
