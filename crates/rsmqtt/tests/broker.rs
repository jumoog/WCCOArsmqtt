//! Integration tests of the C ABI against a real broker.
//!
//! They run only when `RSMQTT_TEST_URI` is set, e.g.
//!   RSMQTT_TEST_URI=tcp://localhost:18830 RSMQTT_TEST_WS_URI=ws://localhost:18831 cargo test
//! (see tests/mosquitto.conf in the repository root for a broker setup).

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::ptr;
use std::time::{Duration, Instant};

use rsmqtt::error::*;
use rsmqtt::*;

fn uri() -> Option<String> {
    std::env::var("RSMQTT_TEST_URI").ok().filter(|s| !s.is_empty())
}

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn last_error() -> String {
    unsafe { CStr::from_ptr(rsmqtt_last_error()).to_string_lossy().into_owned() }
}

/// `prefix` plus 64 random bits: client IDs and topics must not collide with
/// other users of a public test broker (a second client with the same ID
/// makes the broker drop the first).
fn unique(prefix: &str) -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    // RandomState is seeded from the OS RNG
    let mut h = RandomState::new().build_hasher();
    h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    format!("{prefix}-{:016x}", h.finish())
}

/// Minimal safe wrapper for the tests.
struct Cli(*mut RsmqttClient);

#[derive(Debug)]
struct Ev {
    kind: i32,
    op: i32,
    token: u64,
    rc: i32,
    topic: String,
    payload: Vec<u8>,
    qos: i32,
    retained: bool,
    user_prop: Option<String>,
    reason_codes: Vec<i32>,
}

impl Cli {
    fn new(opts: &[(&str, &str)]) -> Self {
        unsafe {
            let o = rsmqtt_options_new();
            for (k, v) in opts {
                let rc = rsmqtt_options_set(o, c(k).as_ptr(), c(v).as_ptr());
                assert_eq!(rc, 0, "set {k}={v}: {}", last_error());
            }
            let mut cli = ptr::null_mut();
            let rc = rsmqtt_client_create(o, &mut cli);
            rsmqtt_options_free(o);
            assert_eq!(rc, 0, "create: {}", last_error());
            Cli(cli)
        }
    }

    fn connect(&self) {
        unsafe {
            let mut tok = 0;
            assert_eq!(rsmqtt_connect(self.0, &mut tok), 0, "connect: {}", last_error());
            // as long as Paho's default connect timeout: a public broker whose
            // IPv6 addresses refuse MQTT costs ~2 s per address before IPv4
            let rc = rsmqtt_wait_for_completion(self.0, tok, 30_000);
            assert_eq!(rc, 0, "connect wait: {}", last_error());
        }
    }

    fn subscribe(&self, filter: &str, qos: i32) {
        unsafe {
            let mut tok = 0;
            let f = c(filter);
            assert_eq!(rsmqtt_subscribe(self.0, f.as_ptr(), qos, 0, ptr::null(), &mut tok), 0);
            assert_eq!(rsmqtt_wait_for_completion(self.0, tok, 10_000), 0, "{}", last_error());
        }
    }

    fn publish(&self, topic: &str, payload: &[u8], qos: i32, props: *const RsmqttProperties) -> u64 {
        unsafe {
            let mut tok = 0;
            let t = c(topic);
            let rc = rsmqtt_publish(self.0, t.as_ptr(), payload.as_ptr().cast(), payload.len(), qos, 0, props, &mut tok);
            assert_eq!(rc, 0, "publish: {}", last_error());
            tok
        }
    }

    fn disconnect(&self) {
        unsafe {
            let mut tok = 0;
            assert_eq!(rsmqtt_disconnect(self.0, 2000, -1, 0, ptr::null(), &mut tok), 0);
            assert_eq!(rsmqtt_wait_for_completion(self.0, tok, 10_000), 0, "{}", last_error());
        }
    }

    fn poll(&self, timeout: Duration) -> Option<Ev> {
        unsafe {
            let mut e = ptr::null_mut();
            let rc = rsmqtt_poll_event(self.0, timeout.as_millis() as i32, &mut e);
            assert!(rc >= 0, "poll: {}", last_error());
            if rc == 0 {
                return None;
            }
            let mut tlen = 0;
            let t = rsmqtt_event_topic(e, &mut tlen);
            let mut plen = 0;
            let p = rsmqtt_event_payload(e, &mut plen);
            let mut buf = [0 as c_char; 128];
            let n = rsmqtt_properties_get_user(rsmqtt_event_properties(e), c("origin").as_ptr(), buf.as_mut_ptr(), buf.len());
            let ev = Ev {
                kind: rsmqtt_event_type(e),
                op: rsmqtt_event_op(e),
                token: rsmqtt_event_token(e),
                rc: rsmqtt_event_rc(e),
                topic: CStr::from_ptr(t).to_string_lossy().into_owned(),
                payload: if p.is_null() { vec![] } else { std::slice::from_raw_parts(p as *const u8, plen).to_vec() },
                qos: rsmqtt_event_qos(e),
                retained: rsmqtt_event_retained(e) != 0,
                user_prop: (n >= 0).then(|| CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()),
                reason_codes: (0..rsmqtt_event_reason_code_count(e)).map(|i| rsmqtt_event_reason_code_at(e, i)).collect(),
            };
            rsmqtt_event_free(e);
            Some(ev)
        }
    }

    /// The next connection event, skipping messages and completions.
    fn next_state(&self) -> Option<i32> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            match self.poll(Duration::from_millis(100)) {
                Some(ev) if ev.kind <= EventKind::Disconnected as i32 => return Some(ev.kind),
                _ => {}
            }
        }
        None
    }

    /// Collects message events until `n` arrived or the timeout expired.
    fn messages(&self, n: usize, timeout: Duration) -> Vec<Ev> {
        let deadline = Instant::now() + timeout;
        let mut out = Vec::new();
        while out.len() < n && Instant::now() < deadline {
            if let Some(ev) = self.poll(Duration::from_millis(100)) {
                if ev.kind == EventKind::Message as i32 {
                    out.push(ev);
                }
            }
        }
        out
    }
}

impl Drop for Cli {
    fn drop(&mut self) {
        unsafe { rsmqtt_client_destroy(self.0) }
    }
}

fn roundtrip(server: &str, version: &str) {
    let topic = unique(&format!("rsmqtt/test/v{version}"));
    let sub = Cli::new(&[("serverURI", server), ("clientId", &unique("sub")), ("MQTTVersion", version)]);
    let publ = Cli::new(&[("serverURI", server), ("clientId", &unique("pub")), ("MQTTVersion", version)]);
    sub.connect();
    publ.connect();
    sub.subscribe(&format!("{topic}/#"), 2);

    for qos in 0..=2 {
        publ.publish(&format!("{topic}/q{qos}"), format!("hello {qos}").as_bytes(), qos, ptr::null());
    }
    let msgs = sub.messages(3, Duration::from_secs(10));
    assert_eq!(msgs.len(), 3, "got {msgs:?}");
    // MQTT orders messages only per topic (and QoS), so the three topics
    // may arrive in any order; check each one by its topic.
    for qos in 0..=2 {
        let t = format!("{topic}/q{qos}");
        let m = msgs.iter().find(|m| m.topic == t).unwrap_or_else(|| panic!("nothing on {t}: {msgs:?}"));
        assert_eq!(m.payload, format!("hello {qos}").as_bytes());
        assert_eq!(m.qos, qos);
    }

    // The publisher got one Complete event per publish.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut completes = 0;
    while completes < 3 && Instant::now() < deadline {
        if let Some(ev) = publ.poll(Duration::from_millis(100)) {
            if ev.kind == EventKind::Complete as i32 && ev.op == OpKind::Publish as i32 {
                assert_eq!(ev.rc, 0);
                assert!(ev.token > 0);
                completes += 1;
            }
        }
    }
    assert_eq!(completes, 3);

    publ.disconnect();
    sub.disconnect();
}

#[test]
fn roundtrip_v5() {
    let Some(u) = uri() else { return eprintln!("RSMQTT_TEST_URI not set; skipped") };
    roundtrip(&u, "5");
}

#[test]
fn roundtrip_v311() {
    let Some(u) = uri() else { return eprintln!("RSMQTT_TEST_URI not set; skipped") };
    roundtrip(&u, "4");
}

#[test]
fn roundtrip_v31() {
    let Some(u) = uri() else { return eprintln!("RSMQTT_TEST_URI not set; skipped") };
    roundtrip(&u, "3");
}

#[test]
fn roundtrip_websocket() {
    let Some(u) = std::env::var("RSMQTT_TEST_WS_URI").ok().filter(|s| !s.is_empty()) else {
        return eprintln!("RSMQTT_TEST_WS_URI not set; skipped");
    };
    roundtrip(&u, "5");
}

/// TLS: RSMQTT_TEST_TLS_URI=mqtts://localhost:18883 and RSMQTT_TEST_CA=<ca.crt>
#[test]
fn tls_trust_store() {
    let (Some(u), Some(ca)) = (
        std::env::var("RSMQTT_TEST_TLS_URI").ok().filter(|s| !s.is_empty()),
        std::env::var("RSMQTT_TEST_CA").ok().filter(|s| !s.is_empty()),
    ) else {
        return eprintln!("RSMQTT_TEST_TLS_URI / RSMQTT_TEST_CA not set; skipped");
    };

    // Our CA: chain and host name verify.
    let cli = Cli::new(&[
        ("serverURI", &u),
        ("clientId", &unique("tls")),
        ("ssl.trustStore", &ca),
        ("ssl.verify", "1"),
    ]);
    cli.connect();
    let topic = unique("rsmqtt/test/tls");
    cli.subscribe(&topic, 1);
    cli.publish(&topic, b"secure", 1, ptr::null());
    let msgs = cli.messages(1, Duration::from_secs(5));
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].payload, b"secure");
    cli.disconnect();

    // Without our CA the self-signed chain must be rejected.
    let bad = Cli::new(&[
        ("serverURI", &u),
        ("clientId", &unique("tlsbad")),
        ("ssl.disableDefaultTrustStore", "0"),
    ]);
    unsafe {
        let mut tok = 0;
        let rc = rsmqtt_connect(bad.0, &mut tok);
        let rc = if rc == 0 { rsmqtt_wait_for_completion(bad.0, tok, 10_000) } else { rc };
        assert!(rc < 0, "untrusted server certificate was accepted");
        eprintln!("untrusted cert rejected: rc={rc} {}", last_error());
    }
}

/// Mutual TLS with an encrypted client key: RSMQTT_TEST_MTLS_URI=mqtts://localhost:18844
/// and RSMQTT_TEST_CERTS=tests/broker/certs (ca.crt, client.crt and
/// client-enc.key, encrypted PKCS#8 with "secret", from make-certs.sh). A
/// relative folder is taken from the repository root, not from the crate's
/// folder that cargo runs the tests in.
#[test]
fn tls_encrypted_client_key() {
    let (Some(u), Some(dir)) = (
        std::env::var("RSMQTT_TEST_MTLS_URI").ok().filter(|s| !s.is_empty()),
        std::env::var("RSMQTT_TEST_CERTS").ok().filter(|s| !s.is_empty()),
    ) else {
        return eprintln!("RSMQTT_TEST_MTLS_URI / RSMQTT_TEST_CERTS not set; skipped");
    };
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join(dir); // an absolute `dir` replaces `root`
    let path = |f: &str| dir.join(f).to_string_lossy().into_owned();
    let (ca, cert, key) = (path("ca.crt"), path("client.crt"), path("client-enc.key"));
    let client = |id: &str, password: &str| {
        Cli::new(&[
            ("serverURI", &u),
            ("clientId", &unique(id)),
            ("ssl.trustStore", &ca),
            ("ssl.keyStore", &cert),
            ("ssl.privateKey", &key),
            ("ssl.privateKeyPassword", password),
        ])
    };

    let cli = client("tlsenc", "secret");
    cli.connect();
    cli.disconnect();

    // A wrong password fails before the handshake, and says why.
    let bad = client("tlsencbad", "wrong");
    unsafe {
        let mut tok = 0;
        let rc = rsmqtt_connect(bad.0, &mut tok);
        let rc = if rc == 0 { rsmqtt_wait_for_completion(bad.0, tok, 10_000) } else { rc };
        assert!(rc < 0, "a wrong key password connected");
        let err = last_error();
        assert!(err.contains("wrong private key password"), "rc={rc} {err}");
    }
}

/// Public broker with a publicly trusted certificate, e.g.
/// RSMQTT_TEST_PUBLIC_TLS_URI=mqtts://broker.hivemq.com:8883 and
/// (optional) RSMQTT_TEST_PUBLIC_WSS_URI=wss://broker.hivemq.com:8884/mqtt
///
/// Shows that no CA file is needed (the system trust store is used), that
/// the host name is checked by default, and what `ssl.verify=0` and
/// `ssl.disableDefaultTrustStore=1` change.
#[test]
fn tls_public_ca_and_hostname() {
    let Some(u) = std::env::var("RSMQTT_TEST_PUBLIC_TLS_URI").ok().filter(|s| !s.is_empty()) else {
        return eprintln!("RSMQTT_TEST_PUBLIC_TLS_URI not set; skipped");
    };
    let try_connect = |opts: &[(&str, &str)]| -> (i32, String) {
        let cli = Cli::new(opts);
        unsafe {
            let mut tok = 0;
            let rc = rsmqtt_connect(cli.0, &mut tok);
            let rc = if rc == 0 { rsmqtt_wait_for_completion(cli.0, tok, 30_000) } else { rc };
            (rc, last_error())
        }
    };

    // 1. no CA file: the system trust store verifies the public certificate
    let cli = Cli::new(&[("serverURI", &u), ("clientId", &unique("tls-public"))]);
    cli.connect();
    let topic = unique("rsmqtt/test/tls-public");
    cli.subscribe(&topic, 1);
    cli.publish(&topic, b"over tls", 1, ptr::null());
    let msgs = cli.messages(1, Duration::from_secs(10));
    assert_eq!(msgs.len(), 1);
    cli.disconnect();
    eprintln!("1. {u} without CA file: connected, round trip ok");

    // 2. same over secure WebSocket
    if let Some(w) = std::env::var("RSMQTT_TEST_PUBLIC_WSS_URI").ok().filter(|s| !s.is_empty()) {
        let cli = Cli::new(&[("serverURI", &w), ("clientId", &unique("wss-public"))]);
        cli.connect();
        cli.disconnect();
        eprintln!("2. {w} without CA file: connected");
    }

    // 3. host name check: connect by IPv4 address -> name mismatch
    let rest = u.split_once("://").unwrap().1;
    let (host, port) = rest.rsplit_once(':').unwrap();
    use std::net::ToSocketAddrs;
    let ip = (host, port.parse::<u16>().unwrap())
        .to_socket_addrs()
        .unwrap()
        .find(|a| a.is_ipv4())
        .expect("IPv4 address")
        .ip();
    let by_ip = format!("mqtts://{ip}:{port}");
    let (rc, err) = try_connect(&[("serverURI", &by_ip), ("clientId", &unique("tls-ip"))]);
    assert!(rc < 0, "certificate accepted for {by_ip} although it is issued for {host}");
    eprintln!("3. {by_ip} (default, host name checked): refused: rc={rc} {err}");

    // 4. ssl.verify=0 waives only the name check; the chain is still verified
    let (rc, err) = try_connect(&[("serverURI", &by_ip), ("clientId", &unique("tls-ip-noverify")), ("ssl.verify", "0")]);
    assert_eq!(rc, 0, "ssl.verify=0 should accept the right certificate under another name: {err}");
    eprintln!("4. {by_ip} with ssl.verify=0: connected");

    // 5. without the system trust store and without a CA file: refused
    let (rc, err) = try_connect(&[("serverURI", &u), ("clientId", &unique("tls-nostore")), ("ssl.disableDefaultTrustStore", "1")]);
    assert!(rc < 0, "connected without any trust anchor");
    eprintln!("5. {u} with ssl.disableDefaultTrustStore=1: refused: rc={rc} {err}");
}

#[test]
fn v5_properties_and_suback() {
    let Some(u) = uri() else { return eprintln!("RSMQTT_TEST_URI not set; skipped") };
    let topic = unique("rsmqtt/test/props");
    let cli = Cli::new(&[("serverURI", &u), ("clientId", &unique("props")), ("MQTTVersion", "5")]);
    cli.connect();

    unsafe {
        // subscribe_many: one valid filter, one the broker must refuse
        // ('#' not last is invalid -> rejected locally), so use two valid
        // ones and check both reason codes.
        let f1 = c(&format!("{topic}/a"));
        let f2 = c(&format!("{topic}/b"));
        let filters = [f1.as_ptr(), f2.as_ptr()];
        let qos = [1, 2];
        let flags = [RSMQTT_SUB_NO_LOCAL, 0];
        let mut tok = 0;
        assert_eq!(rsmqtt_subscribe_many(cli.0, 2, filters.as_ptr(), qos.as_ptr(), flags.as_ptr(), ptr::null(), &mut tok), 0);
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut codes = None;
        while codes.is_none() && Instant::now() < deadline {
            if let Some(ev) = cli.poll(Duration::from_millis(100)) {
                if ev.token == tok {
                    assert_eq!(ev.op, OpKind::Subscribe as i32);
                    codes = Some(ev.reason_codes);
                }
            }
        }
        assert_eq!(codes.unwrap(), vec![1, 2]);

        // no-local on /a: our own message must not come back; /b must.
        let props = rsmqtt_properties_new();
        assert_eq!(rsmqtt_properties_add_user(props, c("origin").as_ptr(), c("rsmqtt").as_ptr()), 0);
        assert_eq!(rsmqtt_properties_add_string(props, RSMQTT_PROP_CONTENT_TYPE_TEST, c("text/plain").as_ptr()), 0);
        // wrong value type is refused
        assert_eq!(rsmqtt_properties_add_int(props, RSMQTT_PROP_CONTENT_TYPE_TEST, 1), RSMQTT_INVALID_ARGUMENT);
        cli.publish(&format!("{topic}/a"), b"local", 1, props);
        cli.publish(&format!("{topic}/b"), b"remote", 1, props);
        rsmqtt_properties_free(props);
    }

    let msgs = cli.messages(2, Duration::from_secs(3));
    assert_eq!(msgs.len(), 1, "no-local not honoured: {msgs:?}");
    assert_eq!(msgs[0].payload, b"remote");
    assert_eq!(msgs[0].user_prop.as_deref(), Some("rsmqtt"));
    cli.disconnect();
}

const RSMQTT_PROP_CONTENT_TYPE_TEST: i32 = 0x03;

#[test]
fn will_message_and_retained() {
    let Some(u) = uri() else { return eprintln!("RSMQTT_TEST_URI not set; skipped") };
    let topic = unique("rsmqtt/test/will");
    let watcher = Cli::new(&[("serverURI", &u), ("clientId", &unique("watch"))]);
    watcher.connect();
    watcher.subscribe(&format!("{topic}/#"), 1);

    let dying = Cli::new(&[
        ("serverURI", &u),
        ("clientId", &unique("dying")),
        ("will.topic", &format!("{topic}/lwt")),
        ("will.payload", "offline"),
        ("will.qos", "1"),
    ]);
    dying.connect();
    unsafe {
        let mut tok = 0;
        // Disconnect "with will message" (v5 reason 0x04).
        assert_eq!(rsmqtt_disconnect(dying.0, 1000, -1, 1, ptr::null(), &mut tok), 0, "{}", last_error());
        assert_eq!(rsmqtt_wait_for_completion(dying.0, tok, 5000), 0);
    }
    let msgs = watcher.messages(1, Duration::from_secs(5));
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].payload, b"offline");

    // retained message is delivered to a late subscriber with retained=1
    let publ = Cli::new(&[("serverURI", &u), ("clientId", &unique("ret"))]);
    publ.connect();
    unsafe {
        let mut tok = 0;
        let t = c(&format!("{topic}/state"));
        assert_eq!(rsmqtt_publish(publ.0, t.as_ptr(), b"on".as_ptr().cast(), 2, 1, 1, ptr::null(), &mut tok), 0);
        assert_eq!(rsmqtt_wait_for_completion(publ.0, tok, 5000), 0);
    }
    let late = Cli::new(&[("serverURI", &u), ("clientId", &unique("late"))]);
    late.connect();
    late.subscribe(&format!("{topic}/state"), 1);
    let msgs = late.messages(1, Duration::from_secs(5));
    assert_eq!(msgs.len(), 1);
    assert!(msgs[0].retained);
    // clear the retained message
    publ_clear(&publ, &format!("{topic}/state"));
}

fn publ_clear(cli: &Cli, topic: &str) {
    unsafe {
        let mut tok = 0;
        let t = c(topic);
        rsmqtt_publish(cli.0, t.as_ptr(), ptr::null(), 0, 1, 1, ptr::null(), &mut tok);
        rsmqtt_wait_for_completion(cli.0, tok, 5000);
    }
}

#[test]
fn errors_are_reported() {
    unsafe {
        // unknown option
        let o = rsmqtt_options_new();
        assert_eq!(rsmqtt_options_set(o, c("noSuchOption").as_ptr(), c("1").as_ptr()), RSMQTT_UNKNOWN_OPTION);
        assert!(last_error().contains("noSuchOption"));
        // missing server URI
        let mut cli = ptr::null_mut();
        assert_eq!(rsmqtt_client_create(o, &mut cli), RSMQTT_NULL_PARAMETER);
        assert!(cli.is_null());
        // bad scheme fails at connect time
        rsmqtt_options_set(o, c("serverURI").as_ptr(), c("foo://localhost:1").as_ptr());
        let rc = rsmqtt_client_create(o, &mut cli);
        if rc == 0 {
            let mut tok = 0;
            let rc = rsmqtt_connect(cli, &mut tok);
            let rc = if rc == 0 { rsmqtt_wait_for_completion(cli, tok, 5000) } else { rc };
            assert!(rc < 0);
            rsmqtt_client_destroy(cli);
        }
        rsmqtt_options_free(o);

        // publish while not connected (no offline buffering) fails
        let cli = Cli::new(&[("serverURI", "tcp://127.0.0.1:1")]);
        let mut tok = 0;
        let rc = rsmqtt_publish(cli.0, c("a").as_ptr(), ptr::null(), 0, 1, 0, ptr::null(), &mut tok);
        let rc = if rc == 0 { rsmqtt_wait_for_completion(cli.0, tok, 2000) } else { rc };
        assert!(rc < 0, "expected failure, got {rc}");

        // bad QoS / NULL handles
        assert_eq!(rsmqtt_publish(cli.0, c("a").as_ptr(), ptr::null(), 0, 3, 0, ptr::null(), &mut tok), RSMQTT_BAD_QOS);
        assert_eq!(rsmqtt_publish(ptr::null_mut(), c("a").as_ptr(), ptr::null(), 0, 1, 0, ptr::null(), &mut tok), RSMQTT_NULL_PARAMETER);
        let mut ev = ptr::null_mut();
        assert_eq!(rsmqtt_poll_event(ptr::null_mut(), 0, &mut ev), RSMQTT_NULL_PARAMETER);
    }
}

#[test]
fn offline_buffering_delivers_after_connect() {
    let Some(u) = uri() else { return eprintln!("RSMQTT_TEST_URI not set; skipped") };
    let topic = unique("rsmqtt/test/offline");
    let sub = Cli::new(&[("serverURI", &u), ("clientId", &unique("osub"))]);
    sub.connect();
    sub.subscribe(&topic, 1);

    let publ = Cli::new(&[
        ("serverURI", &u),
        ("clientId", &unique("opub")),
        ("sendWhileDisconnected", "1"),
        ("allowDisconnectedSendAtAnyTime", "1"),
        ("maxBufferedMessages", "10"),
    ]);
    let tok = publ.publish(&topic, b"buffered", 1, ptr::null());
    unsafe {
        let mut toks = ptr::null_mut();
        let mut n = 0;
        assert_eq!(rsmqtt_get_pending_tokens(publ.0, &mut toks, &mut n), 0);
        let pending = std::slice::from_raw_parts(toks, n).to_vec();
        rsmqtt_free_tokens(toks, n);
        assert!(pending.contains(&tok));
    }
    publ.connect();
    let msgs = sub.messages(1, Duration::from_secs(5));
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].payload, b"buffered");
}

/// persistence=file without restoreMessages: a publish buffered while the
/// broker is away survives the client. The second client opens the store as
/// soon as the first one is destroyed, as the driver does when a broker's
/// Config changes (the store is locked while a client has it open).
#[test]
fn file_persistence_survives_a_new_client() {
    let Some(u) = uri() else { return eprintln!("RSMQTT_TEST_URI not set; skipped") };
    let Some(broker) = u.strip_prefix("tcp://").or_else(|| u.strip_prefix("mqtt://")).map(str::to_owned) else {
        return eprintln!("RSMQTT_TEST_URI is not tcp://; skipped");
    };
    let topic = unique("rsmqtt/test/persist");
    let sub = Cli::new(&[("serverURI", &u), ("clientId", &unique("psub"))]);
    sub.connect();
    sub.subscribe(&topic, 1);

    // the store belongs to client id and URI, so both clients use one address:
    // it closes every connection at first, then forwards to the broker
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = format!("tcp://{}", listener.local_addr().unwrap());
    let online = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let up = online.clone();
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            if !up.load(std::sync::atomic::Ordering::SeqCst) {
                continue;
            }
            let b = std::net::TcpStream::connect(&broker).unwrap();
            let (mut s2, mut b2) = (s.try_clone().unwrap(), b.try_clone().unwrap());
            let (mut s, mut b) = (s, b);
            std::thread::spawn(move || std::io::copy(&mut s, &mut b));
            std::thread::spawn(move || std::io::copy(&mut b2, &mut s2));
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let (id, path) = (unique("ppub"), dir.path().to_string_lossy().into_owned());
    let client = || {
        Cli::new(&[
            ("serverURI", &proxy),
            ("clientId", &id),
            ("persistence", "file"),
            ("persistenceDir", &path),
            ("sendWhileDisconnected", "1"),
            ("allowDisconnectedSendAtAnyTime", "1"),
        ])
    };

    let first = client();
    assert_ne!(try_connect(&first), 0, "the broker is away");
    first.publish(&topic, b"kept", 1, ptr::null());
    std::thread::sleep(Duration::from_millis(500)); // until the store has it
    drop(first);

    online.store(true, std::sync::atomic::Ordering::SeqCst);
    let second = client();
    assert_eq!(try_connect(&second), 0, "{}", last_error());
    let msgs = sub.messages(1, Duration::from_secs(5));
    assert_eq!(msgs.first().map(|m| m.payload.as_slice()), Some(&b"kept"[..]));

    // the host's own disconnect is reported by its token only
    second.disconnect();
    while let Some(ev) = second.poll(Duration::from_millis(300)) {
        assert!(ev.kind != EventKind::ConnectionLost as i32 && ev.kind != EventKind::Disconnected as i32, "{ev:?}");
    }
}


// ----- MQTT v5 enhanced authentication (SCRAM)
//
// Need a broker with SCRAM authentication: RSMQTT_TEST_SCRAM_URI plus
// RSMQTT_TEST_SCRAM_USER / RSMQTT_TEST_SCRAM_PASSWORD, and
// RSMQTT_TEST_SCRAM_METHOD if it is not SCRAM-SHA-256, e.g.
// EMQX with EMQX_AUTHENTICATION__1__MECHANISM=scram (see the README).

fn scram_env() -> Option<(String, String, String)> {
    let get = |n: &str| std::env::var(n).ok().filter(|s| !s.is_empty());
    Some((get("RSMQTT_TEST_SCRAM_URI")?, get("RSMQTT_TEST_SCRAM_USER")?, get("RSMQTT_TEST_SCRAM_PASSWORD")?))
}

/// The method the broker of `scram_env` uses.
fn scram_env_method() -> String {
    std::env::var("RSMQTT_TEST_SCRAM_METHOD").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "SCRAM-SHA-256".into())
}

/// Connects and returns the result code of the connect.
fn try_connect(cli: &Cli) -> i32 {
    unsafe {
        let mut tok = 0;
        let rc = rsmqtt_connect(cli.0, &mut tok);
        if rc != 0 {
            return rc;
        }
        rsmqtt_wait_for_completion(cli.0, tok, 15_000)
    }
}

#[test]
fn scram_built_in() {
    let Some((server, user, password)) = scram_env() else { return };
    let topic = unique("rsmqtt/test/scram");
    let cli = Cli::new(&[
        ("serverURI", &server),
        ("clientId", &unique("scram")),
        ("MQTTVersion", "5"),
        ("auth.method", &scram_env_method()),
        ("username", &user),
        ("password", &password),
    ]);
    assert_eq!(try_connect(&cli), 0, "SCRAM connect: {}", last_error());
    cli.subscribe(&topic, 1);
    cli.publish(&topic, b"authenticated", 1, ptr::null());
    let msgs = cli.messages(1, Duration::from_secs(10));
    assert_eq!(msgs.first().map(|m| m.payload.as_slice()), Some(&b"authenticated"[..]));
    cli.disconnect();

    // a wrong password: the broker refuses the client's proof
    let bad = Cli::new(&[
        ("serverURI", &server),
        ("clientId", &unique("scram")),
        ("MQTTVersion", "5"),
        ("auth.method", &scram_env_method()),
        ("username", &user),
        ("password", "wrong"),
    ]);
    let rc = try_connect(&bad);
    assert_ne!(rc, 0, "a wrong password must not connect");
    // without enhanced authentication the broker does not accept the user
    let plain = Cli::new(&[("serverURI", &server), ("clientId", &unique("scram")), ("MQTTVersion", "5"),
                          ("username", &user), ("password", &password)]);
    assert_ne!(try_connect(&plain), 0, "the broker must require SCRAM for this test");
}

/// Automatic reconnects run the SCRAM exchange again: the connection is cut
/// three times, and each time the client has to come back and work.
#[test]
fn scram_automatic_reconnect() {
    let Some((server, user, password)) = scram_env() else { return };
    let Some(broker) = server.strip_prefix("tcp://").or_else(|| server.strip_prefix("mqtt://")).map(str::to_owned) else {
        return eprintln!("RSMQTT_TEST_SCRAM_URI is not tcp://; skipped");
    };
    // forwards to the broker and hands out each client socket, to cut it
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = format!("tcp://{}", listener.local_addr().unwrap());
    let (tx, sockets) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let mut b = std::net::TcpStream::connect(&broker).unwrap();
            let (mut s2, mut b2) = (s.try_clone().unwrap(), b.try_clone().unwrap());
            if tx.send(s.try_clone().unwrap()).is_err() {
                return;
            }
            std::thread::spawn(move || std::io::copy(&mut s, &mut b));
            std::thread::spawn(move || std::io::copy(&mut b2, &mut s2));
        }
    });

    let topic = unique("rsmqtt/test/scramre");
    let cli = Cli::new(&[
        ("serverURI", &proxy),
        ("clientId", &unique("scramre")),
        ("MQTTVersion", "5"),
        ("auth.method", &scram_env_method()),
        ("username", &user),
        ("password", &password),
        ("automaticReconnect", "1"),
        ("minRetryInterval", "1"),
        ("maxRetryInterval", "2"),
    ]);
    assert_eq!(try_connect(&cli), 0, "{}", last_error());
    assert_eq!(cli.next_state(), Some(EventKind::Connected as i32));
    for round in 1..=3 {
        let socket = sockets.recv_timeout(Duration::from_secs(5)).unwrap();
        socket.shutdown(std::net::Shutdown::Both).unwrap();
        assert_eq!(cli.next_state(), Some(EventKind::ConnectionLost as i32), "round {round}");
        assert_eq!(cli.next_state(), Some(EventKind::Connected as i32), "round {round}: no reconnect");
        cli.subscribe(&topic, 1);
        cli.publish(&topic, format!("round {round}").as_bytes(), 1, ptr::null());
        let msgs = cli.messages(1, Duration::from_secs(5));
        assert_eq!(msgs.first().map(|m| m.payload.clone()), Some(format!("round {round}").into_bytes()));
    }
    cli.disconnect();
    assert_eq!(sockets.try_iter().count(), 1, "one connection per cut, each at the first attempt");
}

/// A SCRAM server of its own (RFC 5802, calculated here with ring, not with the
/// library's client code), for the methods the broker at hand lacks: EMQX has
/// no SCRAM-SHA-1. Accepts `logins` connections, checks the client's proof and
/// closes each connection but the last one right after the login.
fn scram_server(
    method: &'static str,
    password: &'static str,
    logins: usize,
) -> (String, std::thread::JoinHandle<()>) {
    use ring::{digest, hmac, pbkdf2};
    use rsmqtt::base64;
    use std::io::{Read, Write};

    let (hash, mac, kdf) = match method {
        "SCRAM-SHA-1" => (&digest::SHA1_FOR_LEGACY_USE_ONLY, hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, pbkdf2::PBKDF2_HMAC_SHA1),
        "SCRAM-SHA-256" => (&digest::SHA256, hmac::HMAC_SHA256, pbkdf2::PBKDF2_HMAC_SHA256),
        "SCRAM-SHA-512" => (&digest::SHA512, hmac::HMAC_SHA512, pbkdf2::PBKDF2_HMAC_SHA512),
        _ => panic!("{method}"),
    };
    let sign = move |key: &[u8], data: &[u8]| hmac::sign(&hmac::Key::new(mac, key), data).as_ref().to_vec();

    /// Variable byte integer.
    fn varint(mut n: usize, out: &mut Vec<u8>) {
        while n >= 0x80 {
            out.push((n & 0x7f) as u8 | 0x80);
            n >>= 7;
        }
        out.push(n as u8);
    }
    /// A packet with the Authentication Method and Data properties.
    fn packet(kind: u8, head: &[u8], method: &str, data: &str) -> Vec<u8> {
        let mut props = Vec::new();
        for (id, v) in [(0x15, method), (0x16, data)] {
            props.push(id);
            props.extend_from_slice(&(v.len() as u16).to_be_bytes());
            props.extend_from_slice(v.as_bytes());
        }
        let mut body = head.to_vec();
        varint(props.len(), &mut body);
        body.extend(props);
        let mut p = vec![kind];
        varint(body.len(), &mut p);
        p.extend(body);
        p
    }
    /// Reads one packet and returns the authentication data, which starts
    /// with `start` and has its length in the two bytes before.
    fn auth_data(s: &mut std::net::TcpStream, kind: u8, start: &[u8]) -> String {
        let mut b = [0u8; 1];
        s.read_exact(&mut b).unwrap();
        assert_eq!(b[0], kind, "packet type");
        let (mut len, mut shift) = (0usize, 0);
        loop {
            s.read_exact(&mut b).unwrap();
            len |= ((b[0] & 0x7f) as usize) << shift;
            shift += 7;
            if b[0] < 0x80 {
                break;
            }
        }
        let mut body = vec![0u8; len];
        s.read_exact(&mut body).unwrap();
        let at = body.windows(start.len()).position(|w| w == start).expect("no authentication data");
        let n = u16::from_be_bytes([body[at - 2], body[at - 1]]) as usize;
        String::from_utf8(body[at..at + n].to_vec()).unwrap()
    }

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let uri = format!("tcp://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (salt, iterations) = (b"salt of the test", 4096u32);
        let mut salted = vec![0u8; hash.output_len()];
        pbkdf2::derive(kdf, iterations.try_into().unwrap(), salt, password.as_bytes(), &mut salted);
        let stored_key = digest::digest(hash, &sign(&salted, b"Client Key"));
        let server_key = sign(&salted, b"Server Key");

        for login in 1..=logins {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let first = auth_data(&mut s, 0x10, b"n,,n=");
            let first_bare = &first[3..];
            let nonce = format!("{}server{login}", first_bare.split_once(",r=").unwrap().1);
            let server_first = format!("r={nonce},s={},i={iterations}", base64::encode(salt));
            s.write_all(&packet(0xf0, &[0x18], method, &server_first)).unwrap();

            let last = auth_data(&mut s, 0xf0, b"c=biws,");
            let (without_proof, proof) = last.split_once(",p=").unwrap();
            assert_eq!(without_proof, format!("c=biws,r={nonce}"));
            let auth_message = format!("{first_bare},{server_first},{without_proof}");
            // RFC 5802: StoredKey = H(proof XOR signature)
            let signature = sign(stored_key.as_ref(), auth_message.as_bytes());
            let proof = base64::decode(proof.as_bytes()).unwrap();
            assert_eq!(proof.len(), signature.len());
            let client_key: Vec<u8> = proof.iter().zip(&signature).map(|(a, b)| a ^ b).collect();
            assert_eq!(digest::digest(hash, &client_key).as_ref(), stored_key.as_ref(), "wrong client proof");

            let v = format!("v={}", base64::encode(&sign(&server_key, auth_message.as_bytes())));
            s.write_all(&packet(0x20, &[0, 0], method, &v)).unwrap();
            if login == logins {
                // until the client disconnects
                let mut rest = Vec::new();
                s.read_to_end(&mut rest).unwrap();
                assert_eq!(rest.first(), Some(&0xe0), "expected a DISCONNECT");
            }
        }
    });
    (uri, server)
}

/// Login and two automatic reconnects with one method; needs no broker.
fn scram_method(method: &'static str) {
    let (uri, server) = scram_server(method, "pencil", 3);
    let cli = Cli::new(&[
        ("serverURI", &uri),
        ("clientId", &unique("scramm")),
        ("MQTTVersion", "5"),
        ("auth.method", method),
        ("username", "user"),
        ("password", "pencil"),
        ("automaticReconnect", "1"),
        ("minRetryInterval", "1"),
        ("maxRetryInterval", "2"),
    ]);
    assert_eq!(try_connect(&cli), 0, "{method}: {}", last_error());
    let (up, lost) = (Some(EventKind::Connected as i32), Some(EventKind::ConnectionLost as i32));
    for expected in [up, lost, up, lost, up] {
        assert_eq!(cli.next_state(), expected, "{method}");
    }
    cli.disconnect();
    server.join().unwrap();
}

#[test]
fn scram_sha1_login_and_reconnect() {
    scram_method("SCRAM-SHA-1");
}

#[test]
fn scram_sha256_login_and_reconnect() {
    scram_method("SCRAM-SHA-256");
}

#[test]
fn scram_sha512_login_and_reconnect() {
    scram_method("SCRAM-SHA-512");
}

/// A broker that accepts the client without the SCRAM exchange has not shown
/// that it knows the password: the connect fails and the connection is closed.
/// Needs no broker.
#[test]
fn scram_refuses_an_unproven_broker() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let server = format!("tcp://{}", listener.local_addr().unwrap());
    let fake = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut buf = [0u8; 1024];
        assert!(s.read(&mut buf).unwrap() > 0, "no CONNECT");
        // CONNACK: success, Authentication Method only
        let mut ack = vec![0x20, 19, 0, 0, 16, 0x15, 0, 13];
        ack.extend_from_slice(b"SCRAM-SHA-256");
        s.write_all(&ack).unwrap();
        // the client has to close the connection
        while s.read(&mut buf).expect("the connection stayed open") > 0 {}
    });
    let cli = Cli::new(&[
        ("serverURI", &server),
        ("clientId", &unique("scram")),
        ("MQTTVersion", "5"),
        ("auth.method", "SCRAM-SHA-256"),
        ("username", "user"),
        ("password", "secret"),
    ]);
    assert!(try_connect(&cli) < 0, "connected to a broker without proof");
    let err = last_error();
    assert!(err.contains("without the SCRAM exchange"), "{err}");
    while let Some(ev) = cli.poll(Duration::from_millis(300)) {
        assert_ne!(ev.kind, EventKind::Connected as i32, "{ev:?}");
    }
    fake.join().unwrap();
}

/// A host callback that answers with the library's own SCRAM code: the
/// callback path end to end.
extern "C" fn scram_callback(
    ctx: *mut std::os::raw::c_void,
    method: *const c_char,
    data: *const std::os::raw::c_void,
    len: usize,
    reply: *mut rsmqtt::options::AuthReply,
) -> i32 {
    unsafe {
        let s = &*(ctx as *const rsmqtt::scram::Scram);
        assert_eq!(CStr::from_ptr(method).to_str().unwrap(), s.mechanism().name());
        let data = if len == 0 { &[][..] } else { std::slice::from_raw_parts(data as *const u8, len) };
        match s.respond(data) {
            Ok(answer) => rsmqtt_auth_reply_set(reply, answer.as_ptr().cast(), answer.len()),
            Err(_) => 1,
        }
    }
}

#[test]
fn auth_callback() {
    let Some((server, user, password)) = scram_env() else { return };
    let mech = rsmqtt::scram::Mechanism::parse(&scram_env_method()).expect("RSMQTT_TEST_SCRAM_METHOD");
    let scram = Box::new(rsmqtt::scram::Scram::new(mech, &user, password.as_bytes()).unwrap());
    let first = scram.client_first();
    unsafe {
        let o = rsmqtt_options_new();
        for (k, v) in [("serverURI", server.as_str()), ("clientId", &unique("authcb")), ("MQTTVersion", "5"),
                       ("auth.method", mech.name()), ("username", &user)] {
            assert_eq!(rsmqtt_options_set(o, c(k).as_ptr(), c(v).as_ptr()), 0, "{k}: {}", last_error());
        }
        assert_eq!(rsmqtt_options_set_binary(o, c("auth.data").as_ptr(), first.as_ptr().cast(), first.len()), 0);
        let ctx = &*scram as *const rsmqtt::scram::Scram as *mut std::os::raw::c_void;
        assert_eq!(rsmqtt_options_set_auth_callback(o, Some(scram_callback), ctx), 0);
        let mut cli = ptr::null_mut();
        assert_eq!(rsmqtt_client_create(o, &mut cli), 0, "{}", last_error());
        rsmqtt_options_free(o);
        let cli = Cli(cli);
        assert_eq!(try_connect(&cli), 0, "callback connect: {}", last_error());
        cli.disconnect();
    }
}
