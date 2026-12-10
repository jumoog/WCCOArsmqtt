"""Generates the WinCC OA panels of the rsmqtt driver.

    python driver/tools/gen_panels.py

  panels/para/address_rsmqtt.pnl   PARA address panel (driver type "rsmqtt")
  panels/para/rsmqtt_brokers.pnl   broker configuration (_RsMqttBroker DPs)

Both use the classic WinCC OA V14 panel text format. The record layouts are
taken from stock panels: address_sim.pnl (which the WinCC OA SampleDriver
documentation names as the base for own driver panels) and poll_groups.pnl.
The panels are generated rather than hand-written because every LANG entry
needs its UTF-8 byte count.

Object names used by scripts/userPara.ctl (address panel):
    cmbBroker, cmdBrokers, txtTopic, cmbQos, cmbRetain, txtOptions, trans_art,
    einaus, lowlevel, Treiber, lblBrokerState (+ cboAddressActive from
    para/refAddressActive.pnl)
Object names used by the rsmqttPanel*() functions of scripts/libs/rsmqtt.ctl
(broker panel):
    cmbBroker, spinDriver, chkActive, txtUri, txtUris, txtClientId, cmbVersion,
    txtKeepAlive, chkClean, txtUser, txtPassword, txtTrust, txtKeyStore,
    txtKey, txtKeyPassword, chkVerify, txtWillTopic, txtWillPayload, cmbWillQos,
    chkWillRetain, cmbSubQos, cmbPubQos, chkPubRetain, txtOptions, cmbAddOption,
    lblState, lblError, lblInfo, lblMessage, txtSpbHost, txtSpbHost2, lblSpbState,
    tabBrokers, lblShown, lblSnapshot, lblCopyFrom
"""

import re
import sys
from pathlib import Path

PANELS = Path(__file__).resolve().parents[1] / "project" / "panels" / "para"
OPTIONS_RS = Path(__file__).resolve().parents[2] / "crates" / "rsmqtt" / "src" / "options.rs"

# The "add an option" list of the broker panel: every rsmqtt option that has
# no field of its own, as "name=example value". Checked against OPTION_NAMES
# in crates/rsmqtt/src/options.rs (see check_option_list).
PANEL_OPTIONS = [
    # connection
    "connectTimeout=30",
    "automaticReconnect=1",
    "minRetryInterval=1",
    "maxRetryInterval=60",
    "maxInflight=65535",
    "httpProxy=http://proxy:8080",
    "httpsProxy=http://proxy:8080",
    "httpHeader=Name: value",
    # MQTT 5 enhanced authentication (user name and password of the form)
    "auth.method=SCRAM-SHA-256",
    "auth.method=SCRAM-SHA-512",
    "auth.method=SCRAM-SHA-1",
    # MQTT 5 connect properties
    "sessionExpiryInterval=3600",
    "receiveMaximum=65535",
    "maximumPacketSize=268435455",
    "topicAliasMaximum=0",
    "requestResponseInformation=0",
    "requestProblemInformation=1",
    "userProperty=key=value",
    # buffering and persistence
    "sendWhileDisconnected=1",
    "maxBufferedMessages=10000",
    "deleteOldestMessages=1",
    "allowDisconnectedSendAtAnyTime=0",
    "persistence=file",
    "persistenceDir=rsmqtt",
    "restoreMessages=1",
    "persistQos0=0",
    # last will (MQTT 5)
    "will.delayInterval=0",
    "will.messageExpiryInterval=3600",
    "will.contentType=application/json",
    "will.responseTopic=topic",
    "will.payloadFormatIndicator=1",
    "will.userProperty=key=value",
    # TLS
    "ssl.enableServerCertAuth=1",
    "ssl.sslVersion=1.2",
    "ssl.enabledCipherSuites=TLS13_AES_256_GCM_SHA384",
    "ssl.alpn=mqtt",
    "ssl.CApath=C:/certs",
    "ssl.disableDefaultTrustStore=0",
    # redundancy: settings of the second host
    "redu.serverURI=tcp://broker-b:1883",
    "redu.clientId=scada-b",
    "redu.username=user",
]

# rsmqtt options with a field of their own in the broker panel (the key password
# field stores ssl.privateKeyPassword), or not for the driver: auth.data only
# goes with a C authentication callback, the event options are the driver's
NOT_IN_PANEL_LIST = {
    "serveruri", "serveruris", "clientid", "mqttversion", "keepaliveinterval", "cleansession", "cleanstart",
    "username", "password", "ssl.truststore", "ssl.keystore", "ssl.privatekey", "ssl.verify",
    "will.topic", "will.payload", "will.message", "will.qos", "will.retained",
    "auth.data", "completionevents", "maxqueuedevents", "runtimethreads", "ssl.privatekeypassword",
}


def normalize_option(name):
    """As rsmqtt's normalize_name for the names used here: lower case, no _ or -."""
    return name.strip().lower().replace("_", "").replace("-", "")


def check_option_list():
    """Every listed option is an rsmqtt option, and every rsmqtt option is listed or deliberately left out."""
    src = OPTIONS_RS.read_text(encoding="utf-8")
    block = re.search(r"pub const OPTION_NAMES: &\[&str\] = &\[(.*?)\];", src, re.S).group(1)
    known = set(re.findall(r'"([a-z0-9.]+)"', block))
    listed = set()
    for opt in PANEL_OPTIONS:
        name = normalize_option(opt.split("=", 1)[0])
        base = name[len("redu."):] if name.startswith("redu.") else name
        if base not in known:
            sys.exit(f"gen_panels: '{opt}' is not an rsmqtt option ({OPTIONS_RS})")
        if not name.startswith("redu."):
            listed.add(name)
    missing = known - listed - NOT_IN_PANEL_LIST
    if missing:
        sys.exit("gen_panels: rsmqtt options missing from PANEL_OPTIONS (or NOT_IN_PANEL_LIST): " +
                 ", ".join(sorted(missing)))

LANGS = (10000, 10001, 10027)  # de, en, ru (as the stock PARA panels)

FONT_BOLD = "Arial,-1,13,5,700,0,0,0,0,0,0,0,0,0,0,1"
FONT_NORMAL = "Arial,-1,13,5,400,0,0,0,0,0,0,0,0,0,0,1"
FONT_TITLE = "arial,-1,18,5,400,0,0,0,0,0,0,0,0,0,0,1"


def lang(de, en=None, ru=None):
    """Three LANG lines with UTF-8 byte counts."""
    en = de if en is None else en
    ru = en if ru is None else ru
    return [f"LANG:{code} {len(text.encode('utf-8'))} {text}" for code, text in zip(LANGS, (de, en, ru))]


def fonts(font):
    return ["3"] + [f"LANG:{code} {len(font)} {font}" for code in LANGS]


def tip(de="", en=None):
    return ["0", "3"] + lang(de, en) + [""]


def script(src):
    """A CTRL script as a quoted panel string."""
    return '"' + src.replace("\\", "\\\\").replace('"', '\\"') + '" 0'


class Panel:
    """Collects the shape records of one panel."""

    def __init__(self):
        self.shape = 100   # shape ids (stock reference placeholders use 66..77)
        self.serial = 100  # tab order (stock shapes copied below use < 100)
        self.records = []
        self.ox = 0        # added to every x (the broker form sits right of its table)

    def next(self):
        self.shape += 1
        self.serial += 1
        return self.shape, self.serial

    def add(self, rec):
        self.records += rec

    # ----------------------------------------------------------- shapes

    def label(self, name, x, y, w, de, en=None, ru=None, bold=True, font=None, height=14, color='"_3DText"'):
        sid, ser = self.next()
        x += self.ox
        self.add([
            f"2 {sid}", f'"{name}"', '""',
            f'1 {x} {y} E E E 1 E 1 E N {color} E N "_3DFace" E E',
            " E E", f"{ser} 0 0 0 0 0", "E E E",
            *tip(),
            "4", '"sizePolicy" "Fixed Fixed"', '"layoutAlignment" "AlignCenter"',
            '"dashclr"N "_Transparent"', '"antiAliased" "0"',
            f"E E 0 1 1 0 1 E U  1 E {x} {y} {x + w} {y + height}",
            f'0 0 0 "0s" 0 0 0 192 0 0  {x} {y} 1',
            *fonts(font or (FONT_BOLD if bold else FONT_NORMAL)),
            "0 3", *lang(de, en, ru),
        ])

    def frame(self, name, x1, y1, x2, y2, de, en=None):
        """A titled group frame (layout of Frame1 in panels/para/address_iec_qos.pnl)."""
        sid, ser = self.next()
        x1, x2 = x1 + self.ox, x2 + self.ox
        self.add([
            f"30 {sid}", f'"{name}"', '""',
            f'1 {x1} {y2} E E E 1 E 1 E N "_3DText" E N "_Transparent" E E',
            " E E", f"{ser} 0 0 0 0 0", "E E E",
            "1", "3", *lang(""), "",
            "3", '"layoutAlignment" "AlignCenter"', '"dashclr"N "_Transparent"', '"antiAliased" "0"',
            f"E E 0 1 1 0 1 E U  0 E {x1} {y1} {x2} {y2}",
            *fonts(FONT_BOLD),
            "0 3", *lang(de, en),
        ])

    def textfield(self, name, x1, y1, x2, y2, length=1000, password=False, tooltip=("", "")):
        sid, ser = self.next()
        x1, x2 = x1 + self.ox, x2 + self.ox
        fmt = "S" if password else "s"   # "S" hides the input (as vision/loginConfirmation.pnl)
        self.add([
            f"14 {sid}", f'"{name}"', '""',
            f'1 {x1 - 2} {y1} E E E 1 E 1 E N "_WindowText" E N "_Window" E E',
            " E E", f"{ser} 0 0 0 0 0", "E E E",
            *tip(*tooltip),
            "1", '"layoutAlignment" "AlignCenter"', *fonts(FONT_NORMAL),
            f"0  {x1} {y1} {x2} {y2}",
            f'3 "{length}{fmt}" {length} 0 0 0 0 -1  E E E',
        ])

    def combobox(self, name, x1, y1, x2, y2, items=(), init=None, changed=None, tooltip=("", "")):
        """items: list of (de, en) tuples; the first one is preselected."""
        sid, ser = self.next()
        x1, x2 = x1 + self.ox, x2 + self.ox
        rec = [
            f"22 {sid}", f'"{name}"', '""',
            f'1 {x1 - 2} {y1} E E E 1 E 1 E N "_WindowText" E N "_Window" E E',
            " E E", f"{ser} 0 0 0 0 0", "E E E",
            *tip(*tooltip),
            "1", '"layoutAlignment" "AlignCenter"', *fonts(FONT_NORMAL),
            f"0  {x1} {y1} {x2} {y2}",
            str(len(items)),
        ]
        for i, (de, en) in enumerate(items):
            rec += ["3", *lang(de, en), "", "1" if i == 0 else "0"]
        rec.append("")
        # event slots: initialize, changed, (unused)
        rec.append(script(init) if init else "E")
        if init:
            rec.append("")
        rec.append(script(changed) if changed else "E")
        if changed:
            rec.append("")
        rec += ["E", " 0 0"]
        self.add(rec)

    def button(self, name, x1, y1, x2, y2, de, en, click, tooltip=("", "")):
        # layout of cmdNewDp in panels/para/poll_groups.pnl
        sid, ser = self.next()
        x1, x2 = x1 + self.ox, x2 + self.ox
        self.add([
            f"13 {sid}", f'"{name}"', '""',
            f'1 {x1 + 7} {y1 + 12} E E E 1 E 1 E N "_ButtonText" E N "_Button" E E',
            " E E", f"{ser} 0 0 0 0 0", "E E E",
            *tip(*tooltip),
            "1", '"layoutAlignment" "AlignCenter"', *fonts(FONT_NORMAL),
            f"0  {x1} {y1} {x2} {y2}",
            "", "T ", "3", *lang(de, en),
            script(click),
            " E E E",
        ])

    def checkbox(self, name, x1, y1, x2, y2, de, en, tooltip=("", "")):
        # layout of chbPollGroupActive in panels/para/poll_groups.pnl
        sid, ser = self.next()
        x1, x2 = x1 + self.ox, x2 + self.ox
        self.add([
            f"20 {sid}", f'"{name}"', '""',
            f'1 {x1 + 2} {y1 + 2} E E E 1 E 1 E N "_3DText" E N "_3DFace" E E',
            " E E", f"{ser} 0 0 0 0 0", "E E E",
            *tip(*tooltip),
            "1", '"layoutAlignment" "AlignCenter"', *fonts(FONT_NORMAL),
            f"0  {x1} {y1} {x2} {y2}",
            "1", "T ", "3", *lang(de, en), "",
            "0 ", "3", *lang(""),
            "E E", "0 0 0 0 0", "1", "E E",
            "E" + script("main(int button, bool state)\n{\n}"),
        ])

    def spinbox(self, name, x1, y1, x2, y2, lo, hi, tooltip=("", "")):
        # layout of stastu in panels/para/poll_groups.pnl
        sid, ser = self.next()
        x1, x2 = x1 + self.ox, x2 + self.ox
        self.add([
            f"21 {sid}", f'"{name}"', '""',
            f'1 {x1 - 2} {y1} E E E 1 E 1 E N "_WindowText" E N "_Window" E E',
            " E E", f"{ser} 0 0 0 0 0", "E E E",
            *tip(*tooltip),
            "1", '"layoutAlignment" "AlignCenter"', *fonts(FONT_NORMAL),
            f"0  {x1} {y1} {x2} {y2}",
            "0", "", "E",
            script("main()\n{\n}"), "", "E", "",
            f"N {lo} {hi} 1 {lo} 1 1",
        ])

    def table(self, name, x1, y1, x2, y2, columns, clicked, selection_changed=None):
        """columns: (key, width, de, en[, (tooltip de, tooltip en)]); clicked: main(int row, string column, string value);
        selection_changed: main(), the SelectionChanged event (also raised by the arrow keys).
        Layout of tabClassFilter in panels/para/s7plus_displayclassfilter.pnl; SelectionChanged is
        the property "selectionChangedCB" (as BackendsTable in panels/para/archive/NGA/backendConfig.pnl)."""
        sid, ser = self.next()
        x1, x2 = x1 + self.ox, x2 + self.ox
        props = ['"acceptDrops" ""', '"sizePolicy" "Expanding Expanding"', '"layoutAlignment" "AlignCenter"']
        if selection_changed:
            props.append('"selectionChangedCB" ' + script(selection_changed)[:-2])   # without the " 0"
        rec = [
            f"25 {sid}", f'"{name}"', '""',
            f'1 {x1} {y1} E E E 1 E 1 E N "_WindowText" E N "_Window" E E',
            " E E", f"{ser} 0 0 0 0 0", "E E E",
            *tip(),
            str(len(props)), *props,
            *fonts(FONT_NORMAL),
            f"0  {x1} {y1} {x2} {y2}",
            "E" + script(clicked),
        ]
        prefix = f" 1 0 1 {len(columns)} 1 "
        for key, width, de, en, *col_tip in columns:
            # each column: its definition, header, tooltip; its width starts the next line
            rec += [f'{prefix}"{key}" 10 1 0 "s" 3', *lang(de, en), "E", "3", *lang(*(col_tip or [("",)])[0]), ""]
            prefix = f"{width} "
        rec += [prefix, '16 16 "" 1 3', *lang("#1"), "8 30", *fonts(FONT_NORMAL), "0 0 0 0 0 7", "1 0"]
        self.add(rec)


def header(name, width, height, dollars, init, terminate=None):
    lines = [
        "V 14", "3", *lang(name),
        f'PANEL,-1 -1 {width} {height} N "_3DFace" {len(dollars)}',
        *[f'"{d}"' for d in dollars],
        script(init),
    ]
    if terminate:
        lines += [" " + script(terminate), " E E E 1 -1 -1 0  0 0"]
    else:
        lines += [" E E E E 1 -1 -1 0  0 0"]
    lines += [
        '""0  1', "E E 4", '"CBRef" "0"', '"EClose" E', '"dpi" "96"', '"pdpi" "96"',
        "0 0 0", '""', "NC",
        "DISPLAY_LAYER, 1 0 1 0 1 0 1 0 1 0 1 0 1 0 1 0",
        "LAYER, 0 ", "1", "LANG:10000 6 Layer1",
    ]
    return lines


def layers_and_end(refs=()):
    """Other layers, then the reference panels (each a list of lines)."""
    out = []
    for n in range(1, 8):
        out += [f"LAYER, {n} ", "1", f"LANG:10000 6 Layer{n + 1}", "0"]
    for r in refs:
        out += r
    out.append("0")
    return out


def write(name, lines):
    path = PANELS / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {path} ({len(lines)} lines)")


# ============================================================ address panel

ADDRESS_INIT = """main()
{
  string dp;

  if ($1==\"\")
  {
    RootPanelOn(
      \"vision/MessageWarning\",
      paGetCatStr(\"para\",\"warning\"),
      makeDynString(paGetCatStr(\"para\",\"novision\")));
  }
  if (!paIsNative[paMyModuleId()])
  {
    dp = myUiDpName() + \".\";
    dpSetWait(dp+\"PanelOff.ModuleName:_original.._value\",myModuleName(),
          dp+\"PanelOff.PanelName:_original.._value\",\"address\");
  }
  paInitPanel($1,\":_address\");
}

""".replace('\\"', '"')

ADDRESS_TERM = """main()
{
  //IM 106997
  if(mappingHasKey(gMpLastDpLocked,myModuleName()) && (dpSubStr(gMpLastDpLocked[myModuleName()],DPSUB_SYS_DP_EL) == $1) && dpExists(dpSubStr($1,DPSUB_DP_EL)))
    dpSet($1+\":_lock._address._locked\",FALSE);
  if(mappingHasKey(gMpLastDpLocked,myModuleName()))
  {
    gMpLastDpLocked[myModuleName()] = \"\";
    mappingRemove(gMpLastDpLocked,myModuleName());
  }
}""".replace('\\"', '"')

TITLE = [
    "2 14", '"programname"', '""',
    '1 28 10 E E E 1 E 1 E N "_3DText" E N "_Transparent" E E',
    " E E", "14 0 0 0 0 0", "E E E", *tip(),
    "4", '"sizePolicy" "Fixed Fixed"', '"layoutAlignment" "AlignCenter"',
    '"dashclr"N "_Transparent"', '"antiAliased" "0"',
    "E E 0 1 1 0 1 E U  0 E 30 10 260 29",
    '0 2 0 "0s" 0 0 0 192 0 0  30 10 1',
    *fonts(FONT_TITLE),
    "0 3", *lang("Peripherie - MQTT (rsmqtt)", "Periphery - MQTT (rsmqtt)"),
    # z-order placeholders of the reference panels dpe.pnl / lock_unlock.pnl
    '1 66 0 "" 0', "0", '1 68 1 "" 0', "0",
]

LOWLEVEL = [
    "20 12", '"lowlevel"', '""',
    '1 438 128 E E E 1 E 1 E N "_3DText" E N "_3DFace" E E',
    " E E", "90 0 0 0 0 0", "E E E", *tip(),
    "1", '"layoutAlignment" "AlignCenter"', *fonts(FONT_NORMAL),
    "0  438 128 581 156",
    "1", "T ", "3", *lang("Alt/Neu-Vergleich", "Old/new comparison", "Сравн. стар./нов."), "",
    "0 ", "3", *lang(""),
    "E E", "0 0 0 0 0", "1", "E E",
    # placeholder of para/buttons.pnl
    'EE1 70 2 "0" 0', "0",
]

DRIVER = [
    "21 35", '"Treiber"', '""',
    '1 496.6071428571428 63 E E E 1 E 1 E N "_WindowText" E N "_Window" E E',
    " E E", "91 0 0 0 0 0", "E E E", *tip(),
    "1", '"layoutAlignment" "AlignCenter"', *fonts(FONT_NORMAL),
    "0  498 63 597 89",
    "0", "", "E",
    script('#uses "driverSettings"\n\nmain()\n{\n  drvsCheckRunningDrvType("RSMQTT", this, $1);\n}'),
    "", "E", "", "N 1 256 1 1 1 1",
    # placeholder + position of para/refAddressActive.pnl
    '1 76 3 "" 0', '31 "transform" 0 0 1 0 1 -230 222', "0",
]

ADDRESS_REFS = [
    ['3 0 "" -1', '"layoutAlignment" "AlignCenter"', '"" ""',
     '"para/dpe.pnl" 308 10 T 0 1 0 1 2 0', "1", '"$DPE""$1"'],
    ['3 1 "" -1', '"layoutAlignment" "AlignCenter"', '"" ""',
     '"para/lock_unlock.pnl" 6 12 T 0 1 0 1 0 -3', "1", '"$1""$1"'],
    ['3 2 "" -1', '"layoutAlignment" "AlignCenter"', '"" ""',
     '"para/buttons.pnl" 220 440 T 0 1 0 1 -210 5', "0"],
    ['3 3 "Group5" -1', '"layoutAlignment" "AlignCenter"', '"" ""',
     '"para/refAddressActive.pnl" 10 450 T 36 1 0 1 330 -224', "0"],
    ['3 4 "PANEL_REF1" -1', '"layoutAlignment" "AlignNone"', '"" ""',
     '"para/addressVerifyButton.pnl" 246 440 T 44 1 0 1 -1 0', "1", '"$1""$1"'],
]

BROKER_INIT = """#uses "rsmqtt"

main()
{
  string current = this.text;
  this.editable = TRUE;
  this.items = rsmqttGetAllBrokers();
  this.text = current;
}"""

BROKER_CHANGED = """#uses "rsmqtt"

main()
{
  string broker = this.text;
  int drv = rsmqttGetBrokerDriver(broker);
  if ( drv > 0 )
    Treiber.text = drv;
  lblBrokerState.text = rsmqttBrokerStatusLine(broker);
  lblBrokerState.foreCol = "_3DText";
}"""

BROKERS_BUTTON = """#uses "rsmqtt"

main()
{
  dyn_float df;
  dyn_string ds;
  ChildPanelOnCentralModalReturn("para/rsmqtt_brokers.pnl", "MQTT broker (rsmqtt)",
                                 makeDynString("$broker:" + cmbBroker.text), df, ds);

  // the broker list may have changed; take over the broker chosen there
  string broker = cmbBroker.text;
  if ( dynlen(df) > 0 && df[1] == 1 && dynlen(ds) > 0 && ds[1] != "" )
    broker = ds[1];
  cmbBroker.items = rsmqttGetAllBrokers();
  cmbBroker.text = broker;
  int drv = rsmqttGetBrokerDriver(broker);
  if ( drv > 0 )
    Treiber.text = drv;
  lblBrokerState.text = rsmqttBrokerStatusLine(broker);
  lblBrokerState.foreCol = "_3DText";
}"""


def address_panel():
    p = Panel()
    p.add(TITLE)
    # row 1
    p.label("lblBroker", 20, 45, 60, "Broker")
    p.label("lblTopic", 230, 45, 60, "Topic")
    p.label("Text6", 500, 45, 100, "Treibernummer", "Driver number", "№ драйвера")
    # row 2
    p.label("lblDatatype", 20, 110, 120, "Datentyp", "Data type", "Тип данных")
    p.label("lblQos", 230, 110, 40, "QoS")
    p.label("lblRetain", 330, 110, 60, "Retain")
    # row 3
    p.label("lblDirection", 20, 180, 120, "Richtung", "Direction", "Режим")
    p.label("lblOptions", 230, 180, 160, "Weitere Optionen", "More options")
    # row 4: JSON
    p.label("lblJsonPath", 230, 258, 130, "JSON-Pfad", "JSON path")
    p.label("lblTsPath", 364, 258, 130, "Zeitstempel-Pfad", "Timestamp path")
    # hints
    p.label("lblHint1", 20, 318, 580,
            "Eingang: Topic darf + und # enthalten, $share/<Gruppe>/... für Shared Subscriptions.",
            "Input: the topic may contain + and #, $share/<group>/... for shared subscriptions.",
            bold=False)
    p.label("lblHint2", 20, 336, 580,
            "Topic $state = Verbindungszustand (1/0).  Optionen: nolocal; rap; rh=0|1|2; merge",
            "Topic $state = connection state (1/0).  Options: nolocal; rap; rh=0|1|2; merge",
            bold=False)
    p.label("lblHint3", 20, 354, 580,
            "JSON-Pfad z.B. data.temp, values[0], ['a.b']; leer = ganze Nutzdaten.",
            "JSON path e.g. data.temp, values[0], ['a.b']; empty = whole payload.",
            bold=False)
    p.label("lblHint4", 20, 372, 580,
            "Zeitstempel: ISO 8601 oder s/ms seit 1970.  dyn-Elemente: JSON-Array (dyn_blob: Base64).",
            "Timestamp: ISO 8601 or s/ms since 1970.  dyn elements: JSON array (dyn_blob: base64).",
            bold=False)
    p.label("lblHint5", 20, 390, 580,
            "Sparkplug B: Topic $spb/<Gruppe>/<Edge Node>[/<Gerät>], Option metric=<Name> oder online.",
            "Sparkplug B: topic $spb/<group>/<edge node>[/<device>], option metric=<name> or online.",
            bold=False)
    p.label("lblBrokerState", 20, 412, 580, "", bold=False)

    p.textfield("txtTopic", 228, 63, 492, 89)
    p.textfield("txtOptions", 228, 198, 492, 224, length=255)
    p.checkbox("chkJson", 18, 276, 222, 302, "JSON-Nutzdaten", "JSON payload")
    p.textfield("txtJsonPath", 228, 276, 358, 302, length=255)
    p.textfield("txtTsPath", 362, 276, 492, 302, length=255)

    p.combobox("trans_art", 18, 128, 222, 154, [
        ("Text (String)", "Text (string)"),
        ("Ganzzahl 32 Bit", "Integer 32 bit"),
        ("Ganzzahl 32 Bit vorzeichenlos", "Unsigned integer 32 bit"),
        ("Ganzzahl 64 Bit", "Integer 64 bit"),
        ("Ganzzahl 64 Bit vorzeichenlos", "Unsigned integer 64 bit"),
        ("Gleitkomma (double)", "Float (double)"),
        ("Bool", "Boolean"),
        ("Blob (Rohdaten)", "Blob (raw bytes)"),
    ])
    p.add(LOWLEVEL)
    p.add(DRIVER)
    p.combobox("einaus", 18, 198, 222, 224, [
        ("Ausgang (Publish)", "Output (publish)"),
        ("Eingang (Subscribe)", "Input (subscribe)"),
        ("Ein-/Ausgang", "Input/Output"),
    ])
    p.combobox("cmbQos", 228, 128, 322, 154, [
        ("Standard", "Default"), ("0", "0"), ("1", "1"), ("2", "2"),
    ])
    p.combobox("cmbRetain", 328, 128, 430, 154, [
        ("Standard", "Default"), ("Nein", "No"), ("Ja", "Yes"),
    ])
    p.button("cmdBrokers", 194, 62, 222, 90, "...", "...", BROKERS_BUTTON,
             tooltip=("Broker anlegen und bearbeiten", "Create and edit brokers"))
    p.combobox("cmbBroker", 18, 63, 190, 89, init=BROKER_INIT, changed=BROKER_CHANGED)

    lines = header("address_rsmqtt", 620, 480, ["$1"], ADDRESS_INIT, ADDRESS_TERM)
    lines += p.records
    # placeholder of para/addressVerifyButton.pnl, end of layer 0
    lines += ['1 77 4 "" 0', "0", "0"]
    lines += layers_and_end(ADDRESS_REFS)
    write("address_rsmqtt.pnl", lines)


# ============================================================= broker panel

BROKERS_PANEL_INIT = """#uses "rsmqtt"

main()
{
  string broker;
  if ( isDollarDefined("$broker") )
    broker = getDollarValue("$broker");
  rsmqttPanelInit(broker);
}"""

SELECT_CHANGED = """#uses "rsmqtt"

main()
{
  // an existing broker was picked (typing a new name keeps the form)
  if ( dynContains(this.items, this.text) > 0 )
    rsmqttPanelSelect(this.text);
  else
    rsmqttPanelUpdateState();
}"""

# a click shows the broker (also the selected one again, e.g. after New);
# SelectionChanged covers the arrow keys. Both read the selection itself.
TABLE_CLICKED = """#uses "rsmqtt"

main(int row, string column, string value)
{
  rsmqttPanelTableSelectionChanged();
}"""

TABLE_SELECTION_CHANGED = """#uses "rsmqtt"

main()
{
  rsmqttPanelTableSelectionChanged();
}"""

CLOSE_CLICKED = """#uses "rsmqtt"

main()
{
  if ( !rsmqttPanelConfirmDiscard() )
    return;
  string broker;
  getValue("cmbBroker", "text", broker);
  PanelOffReturn(makeDynFloat(1), makeDynString(broker));
}"""


def lib_click(call):
    """A button script that calls one rsmqtt.ctl function."""
    return '#uses "rsmqtt"\n\nmain()\n{\n  ' + call + ';\n}'


def broker_panel():
    # Layout as the stock driver panels (para/mqtt.pnl): titled group frames,
    # labels left of their fields, hints in tooltips. The broker list on the
    # left, the form of the selected broker in two columns of frames right of it.
    W, H = 1250, 744
    LW = 130                      # label column inside a frame
    ROW, FH = 32, 26              # row pitch, field height
    C1, C2 = (490, 860), (870, 1240)  # the two form columns

    def rows(n):
        """Height of a frame with n rows."""
        return 28 + ROW * n

    p = Panel()

    def field_row(col, y, i, lname, de, en=None, tooltip=None):
        """Label of row i in the frame at (col, y); returns (x1, y1, x2, y2) of its field."""
        ry = y + 24 + ROW * i
        if de:
            p.label(lname, col[0] + 12, ry + 6, LW - 8, de, en, bold=False)
        return col[0] + 12 + LW, ry, col[1] - 12, ry + FH

    p.label("lblTitle", 12, 10, 400, "MQTT-Broker (rsmqtt)", font=FONT_TITLE, height=24)

    # ------------------------------------------------------------ frames
    # drawn first, so they lie below the fields
    y1, y2, y3, y4 = 174, 370, 502, 634
    p.frame("frBrokers", 10, 48, 470, 694, "Broker", "Brokers")
    p.frame("frStatus", C1[0], 84, C2[1], 164, "Status", "Status")
    p.frame("frConn", C1[0], y1, C1[1], y1 + rows(5), "Verbindung", "Connection")
    p.frame("frTls", C2[0], y1, C2[1], y1 + rows(5), "TLS-Verschlüsselung", "TLS encryption")
    p.frame("frAuth", C1[0], y2, C1[1], y2 + rows(3), "Anmeldung", "Login")
    p.frame("frWill", C2[0], y2, C2[1], y2 + rows(3), "Letzter Wille", "Last will")
    p.frame("frDefaults", C1[0], y3, C1[1], y3 + rows(3), "Vorgaben für Adressen", "Address defaults")
    p.frame("frSpb", C2[0], y3, C2[1], y3 + rows(3), "Sparkplug B Host Application", "Sparkplug B host application")
    p.frame("frAdvanced", C1[0], y4, C2[1], y4 + rows(1), "Erweitert", "Advanced")

    # ------------------------------------------------------------ name, driver, active
    p.label("lblBrokerName", C1[0] + 12, 54, LW - 8, "Name", bold=False)
    # editable: a new broker's name is typed here
    p.combobox("cmbBroker", C1[0] + 12 + LW, 48, C1[1] - 12, 74,
               init="main()\n{\n  this.editable = TRUE;\n}", changed=SELECT_CHANGED,
               tooltip=("Broker auswählen oder Namen eines neuen Brokers eingeben",
                        "Pick a broker or type the name of a new one"))
    p.label("lblDrv", C2[0] + 12, 54, LW - 8, "Treiber", "Driver", bold=False)
    p.spinbox("spinDriver", C2[0] + 12 + LW, 48, C2[0] + 12 + LW + 70, 74, 1, 255,
              tooltip=("Nummer des Treibers WCCOArsmqtt, der den Broker bedient",
                       "Number of the WCCOArsmqtt driver serving this broker"))
    p.checkbox("chkActive", C2[0] + 12 + LW + 90, 48, C2[1] - 12, 74, "Aktiv", "Active",
               tooltip=("Aus: keine Verbindung zum Broker", "Off: no connection to the broker"))

    # ------------------------------------------------------------ status
    p.label("lblState", C1[0] + 12, 104, 600, "", bold=True)
    p.label("lblInfo", C1[0] + 12, 122, 600, "", bold=False)
    p.label("lblError", C1[0] + 12, 140, 600, "", bold=False, color="{200,0,0}")
    p.button("cmdReconnect", C2[1] - 132, 102, C2[1] - 12, 130, "Neu verbinden", "Reconnect",
             lib_click("rsmqttPanelReconnect()"),
             tooltip=("Verbindung trennen und neu aufbauen", "Disconnect and connect again"))

    # ------------------------------------------------------------ connection
    p.textfield("txtUri", *field_row(C1, y1, 0, "lblUri", "Adresse", "Address"),
                tooltip=("z.B. tcp://host:1883, mqtts://host:8883, ws://host:9001/mqtt",
                         "e.g. tcp://host:1883, mqtts://host:8883, ws://host:9001/mqtt"))
    p.textfield("txtUris", *field_row(C1, y1, 1, "lblUris", "Ausweichadressen", "Fail-over"),
                tooltip=("Weitere Adressen für Failover, durch Leerzeichen getrennt",
                         "More addresses for fail-over, separated by spaces"))
    x1, ry, _, _ = field_row(C1, y1, 2, "lblVersion", "MQTT-Version", "MQTT version")
    p.combobox("cmbVersion", x1, ry, x1 + 120, ry + FH, [
        ("Standard (5)", "Default (5)"), ("3.1", "3.1"), ("3.1.1", "3.1.1"), ("5", "5"),
    ])
    x1, ry, _, _ = field_row(C1, y1, 3, "lblKeepAlive", "Keep-Alive", "Keep alive")
    p.textfield("txtKeepAlive", x1, ry, x1 + 60, ry + FH, length=10,
                tooltip=("In Sekunden", "In seconds"))
    p.label("lblKeepAliveUnit", x1 + 66, ry + 6, 20, "s", bold=False)
    x1, ry, x2, _ = field_row(C1, y1, 4, "", "")
    p.checkbox("chkClean", x1 - 2, ry, x2, ry + FH, "Clean Session", "Clean session",
               tooltip=("Jede Verbindung beginnt eine neue Sitzung (MQTT 5: Clean Start)",
                        "Every connection starts a new session (MQTT 5: clean start)"))

    # ------------------------------------------------------------ TLS
    tls = ("Nur für mqtts://, ssl://, wss://", "Only for mqtts://, ssl://, wss://")
    p.textfield("txtTrust", *field_row(C2, y1, 0, "lblTrust", "CA-Zertifikate", "CA certificates"),
                tooltip=("PEM-Datei; leer: Zertifikatsspeicher des Systems. " + tls[0],
                         "PEM file; empty: the system's certificate store. " + tls[1]))
    p.textfield("txtKeyStore", *field_row(C2, y1, 1, "lblKeyStore", "Client-Zertifikat", "Client certificate"),
                tooltip=("PEM-Datei, für die Anmeldung per Zertifikat (mTLS)",
                         "PEM file, for login with a certificate (mTLS)"))
    p.textfield("txtKey", *field_row(C2, y1, 2, "lblKey", "Privater Schlüssel", "Private key"),
                tooltip=("PEM-Datei des Client-Zertifikats", "PEM file of the client certificate"))
    # an encrypted key (ENCRYPTED PRIVATE KEY); stored as ssl.privateKeyPassword in Config.Options
    p.textfield("txtKeyPassword", *field_row(C2, y1, 3, "lblKeyPassword", "Schlüssel-Passwort", "Key password"),
                length=255, password=True,
                tooltip=("Nur für einen verschlüsselten Schlüssel", "Only for an encrypted key"))
    x1, ry, x2, _ = field_row(C2, y1, 4, "", "")
    p.checkbox("chkVerify", x1 - 2, ry, x2, ry + FH, "Hostnamen prüfen", "Verify host name",
               tooltip=("Das Zertifikat muss auf den Hostnamen der Adresse lauten",
                        "The certificate must name the host of the address"))

    # ------------------------------------------------------------ login
    p.textfield("txtClientId", *field_row(C1, y2, 0, "lblClientId", "Client-ID", "Client ID"), length=255,
                tooltip=("Leer: wird automatisch vergeben", "Empty: assigned automatically"))
    p.textfield("txtUser", *field_row(C1, y2, 1, "lblUser", "Benutzer", "User name"), length=255)
    p.textfield("txtPassword", *field_row(C1, y2, 2, "lblPassword", "Passwort", "Password"),
                length=255, password=True)

    # ------------------------------------------------------------ last will
    p.textfield("txtWillTopic", *field_row(C2, y2, 0, "lblWillTopic", "Topic"),
                tooltip=("Leer: kein letzter Wille", "Empty: no last will"))
    p.textfield("txtWillPayload", *field_row(C2, y2, 1, "lblWillPayload", "Nutzdaten", "Payload"))
    x1, ry, x2, _ = field_row(C2, y2, 2, "lblWillQos", "QoS")
    p.combobox("cmbWillQos", x1, ry, x1 + 60, ry + FH, [("0", "0"), ("1", "1"), ("2", "2")])
    p.checkbox("chkWillRetain", x1 + 80, ry, x2, ry + FH, "Retain", "Retain")

    # ------------------------------------------------------------ address defaults
    dflt = ("Für Adressen mit der Einstellung Standard", "For addresses set to Default")
    x1, ry, _, _ = field_row(C1, y3, 0, "lblSubQos", "Subscribe-QoS", "Subscribe QoS")
    p.combobox("cmbSubQos", x1, ry, x1 + 60, ry + FH, [("0", "0"), ("1", "1"), ("2", "2")], tooltip=dflt)
    x1, ry, _, _ = field_row(C1, y3, 1, "lblPubQos", "Publish-QoS", "Publish QoS")
    p.combobox("cmbPubQos", x1, ry, x1 + 60, ry + FH, [("0", "0"), ("1", "1"), ("2", "2")], tooltip=dflt)
    x1, ry, x2, _ = field_row(C1, y3, 2, "", "")
    p.checkbox("chkPubRetain", x1 - 2, ry, x2, ry + FH, "Publish mit Retain", "Publish retained", tooltip=dflt)

    # ------------------------------------------------------------ Sparkplug B
    # (the options sparkplug.hostId / redu.sparkplug.hostId)
    p.textfield("txtSpbHost", *field_row(C2, y3, 0, "lblSpbHost", "Host-ID", "Host ID"), length=255,
                tooltip=("Leer: keine primäre Host Application; Sparkplug-Adressen lesen und schreiben trotzdem",
                         "Empty: no primary host application; Sparkplug addresses read and write all the same"))
    p.textfield("txtSpbHost2", *field_row(C2, y3, 1, "lblSpbHost2", "Host-ID Host 2", "Host ID host 2"),
                length=255,
                tooltip=("Host-ID des zweiten Servers eines redundanten Systems",
                         "Host ID of the second server of a redundant system"))
    _, ry, _, _ = field_row(C2, y3, 2, "", "")
    p.label("lblSpbState", C2[0] + 12, ry + 6, C2[1] - C2[0] - 24, "", bold=False)

    # ------------------------------------------------------------ advanced
    x1, ry, x2, _ = field_row((C1[0], C2[1]), y4, 0, "lblOptions", "Optionen", "Options")
    p.textfield("txtOptions", x1, ry, C2[0] + 12 + LW - 8, ry + FH,
                tooltip=("Weitere rsmqtt-Optionen als name=wert, durch ; getrennt",
                         "More rsmqtt options as name=value, separated by ;"))
    # picking an option adds it with an example value to txtOptions
    p.combobox("cmbAddOption", C2[0] + 12 + LW, ry, x2, ry + FH,
               [("Option hinzufügen ...", "Add an option ...")] + [(o, o) for o in PANEL_OPTIONS],
               changed=lib_click("rsmqttPanelAddOption()"),
               tooltip=("Fügt die Option mit einem Beispielwert hinzu", "Adds the option with an example value"))

    # ------------------------------------------------------------ broker list
    p.table("tabBrokers", 20, 70, 460, 650, [
        ("broker", 100, "Name", "Name"),
        ("drv", 50, "Treiber", "Driver"),
        ("state", 100, "Zustand", "State"),
        ("io", 70, "Ein / Aus", "In / out",
         ("Empfangene / gesendete Nachrichten", "Messages received / sent")),
        ("error", 200, "Letzter Fehler", "Last error"),
    ], TABLE_CLICKED, TABLE_SELECTION_CHANGED)
    # New only clears the form; re-setting the items would select the first
    # broker again and Save would overwrite it.
    p.button("cmdNew", 20, 658, 110, 686, "Neu", "New", lib_click("rsmqttPanelNew()"),
             tooltip=("Neuen Broker anlegen", "Create a new broker"))
    p.button("cmdCopy", 116, 658, 206, 686, "Kopieren", "Copy", lib_click("rsmqttPanelCopy()"),
             tooltip=("Neuen Broker mit dieser Konfiguration anlegen", "New broker with this configuration"))
    p.button("cmdDelete", 212, 658, 302, 686, "Löschen", "Delete", lib_click("rsmqttPanelDelete()"),
             tooltip=("Ausgewählten Broker löschen", "Delete the selected broker"))

    # ------------------------------------------------------------ message, buttons
    p.label("lblMessage", 12, 712, 1000, "", bold=True)
    p.button("cmdSave", 1030, 704, 1130, 732, "Speichern", "Save", lib_click("rsmqttPanelSave()"))
    p.button("cmdClose", 1140, 704, 1240, 732, "Schließen", "Close", CLOSE_CLICKED)

    # panel state, hidden by rsmqttPanelInit: the broker shown, the form as
    # last shown or saved (unsaved changes), the broker a copy was made from
    p.label("lblShown", 20, 712, 100, "", bold=False)
    p.label("lblSnapshot", 20, 712, 100, "", bold=False)
    p.label("lblCopyFrom", 20, 712, 100, "", bold=False)

    lines = header("rsmqtt_brokers", W, H, ["$broker"], BROKERS_PANEL_INIT)
    lines += p.records
    lines += ["0"]   # end of layer 0
    lines += layers_and_end()
    write("rsmqtt_brokers.pnl", lines)


if __name__ == "__main__":
    check_option_list()
    address_panel()
    broker_panel()
