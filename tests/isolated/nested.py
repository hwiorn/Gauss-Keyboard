#!/usr/bin/python3
"""Isolated KWin and Xvfb integration. Run with python3, not in an existing desktop.
Build both via cargo build --locked --features gui and cargo build --locked
--manifest-path tests/isolated/driver/Cargo.toml. Place both executables
(gauss-keyboard and gauss-isolated-click) side by side on the test machine.
Run: python3 tests/isolated/nested.py /path/to/gauss-keyboard
Requires kwin_wayland --virtual, zenity, wayland-info, dbus-run-session, lavapipe.
Modes: edit (GTK) and qt (KDialog) check q,w,Backspace,e,Ctrl+A,r.
edit-safe and qt-safe check refusal (not a shortcut pass) plus a clean next target.
hide toggles the app controls twice, validating only visible keys commit.
reopen checks three focused fields separated by editor exits. It is not a hide test.
touch injects one touch via the private KWin socket, not physical hardware.
hold and hold-touch check q -> 1 after 650ms. select checks two fingers on Space,
select-safe asserts refusal, not selection. cancel and drop check cancellation and driver disconnect without touch-up.
kwrite edits a blank temporary file in a new user and network namespace.
x11 checks settings and preview; phone resizes each to 360x300.
Use ja|pinyin|chewing to check native GTK conversion. Optional final
unlocked|locked|unknown selects private session_fixture.py or unavailable
logind. Test raw only: ja password, ja locked, locale ja locked.
locale ID starts a fresh single-language XIM case; compares exact UTF-8 target bytes.
xim opts a private libX11 client into @im=gauss, locale ko_KR.UTF-8.
symbols checks that untrusted XIM targets receive no tool input.
Run Xvfb modes sequentially with xdotool, xwininfo, xprop, and libX11.so.6.
legacy uses baseline ca1ba968 coordinates, regression reproduces its y604
candidate-row jump. Default expects a separate reserved candidate row,
identical Y for q and r before and after suggestions. Evidence goes in
the printed private temporary directory. No regular display is inherited.
"""
from pathlib import Path
import subprocess as sp
import json
import sys
import tempfile

cases = dict(item.split(":") for item in (
    "ar:ض az:q be:й bg:я bs:z ca:q chewing:你好 cs:z da:q de:z el:ε en:q "
    "en@dv:' eo:q es:á fa:ض fi:q fr:a fr-ch:z gd:q he:ק hr:z hu:z is:q "
    "it:q ja:日本 ko:한글 lt:q lv:q mk:љ nb:q nl:q pinyin:你好 pl:q pt:q "
    "ro:q ru:й sl:z sr:љ sv:q th:ไ tr:ı uk:й").split())
password=sys.argv[-1]=="password"
if password: sys.argv[-1]="unlocked"
monitor=sys.argv.pop() if sys.argv[-1] in ("unlocked","locked","unknown") else None
locale_id = None
if len(sys.argv)==4 and sys.argv[2]=="locale" and sys.argv[3] in cases:
    locale_id=sys.argv.pop()
    sys.argv[2]="xim"
if sys.argv[2:] in [["ja"],["pinyin"],["chewing"]]:
    locale_id=sys.argv[2]
binary = Path(sys.argv[1]).resolve(strict=True)
if sys.argv[2:] not in [[],["ja"],["pinyin"],["chewing"],["compact"],["phone"],["xim"],["symbols"],["x11"],["legacy"],["regression"],["edit"],["qt"],["reopen"],["touch"],["hide"],["edit-safe"],["qt-safe"],["select"],["select-safe"],["cancel"],["drop"],["kwrite"],["hold"],["hold-touch"]]:
    sys.exit("usage: nested.py /path/to/gauss-keyboard [locale ID|compact|phone|xim|symbols|x11|legacy|regression|edit|qt|reopen|touch|hide|edit-safe|qt-safe|select|select-safe|cancel|drop|kwrite|hold|hold-touch]")
x11 = sys.argv[2:] in [["x11"],["phone"],["xim"],["symbols"]]
d = Path(tempfile.mkdtemp(prefix="gauss-nested-",dir="/tmp"))
print(d,flush=True)
(d/"runtime").mkdir(mode=0o700)
(d/"fb").mkdir()
(d/"config/gauss").mkdir(parents=True)
(d/"config/gauss/settings.json").write_text('{"languages":["en","ko"],"voice_enabled":false}')
if (password or monitor=="locked") and (locale_id!="ja" or (password and x11)):
    sys.exit("Use ja password, ja locked, or locale ja locked")
if locale_id:
    (d/"config/gauss/settings.json").write_text(json.dumps({"languages":[locale_id],"voice_enabled":False,"show_suggestions":False}))
    (d/"expected").write_text(cases[locale_id]+(" " if locale_id in ("ko",) else ""))
    if monitor=="locked":
        (d/"expected").write_text("njhknあ")
    points="52:158"
    if cases[locale_id]=="z": points="505:158"
    if locale_id in ("el","he"): points="232:158"
    if locale_id=="tr": points="687:158"
    if locale_id=="es": points="52:127"
    if locale_id=="th": points="142:158"
    if locale_id=="ko": points="460:196 762:196 158:196 324:140 762:245 358:196 460:305"
    if locale_id=="ja": points="663:273 687:196 561:235 777:196 663:273 70:120"
    if locale_id=="pinyin": points="663:264 687:173 561:219 57:219 777:173 70:120"
    if locale_id=="chewing": points="158:235 596:196 358:273 860:235 70:120"
    (d/"points").write_text(points)
(d/"gauss").symlink_to(binary)
if not x11:
    (d/"driver").symlink_to(binary.with_name("gauss-isolated-click").resolve(strict=True))
env=dict(HOME=str(d),XDG_RUNTIME_DIR=str(d/"runtime"),XDG_CONFIG_HOME=str(d/"config"),XDG_STATE_HOME=str(d/"state"),XDG_DATA_HOME=str(d/"data"),XDG_CACHE_HOME=str(d/"cache"),PATH="/usr/bin:/bin",LANG="C.UTF-8",LIBGL_ALWAYS_SOFTWARE="1",VK_DRIVER_FILES="/usr/share/vulkan/icd.d/lvp_icd.x86_64.json",GSETTINGS_BACKEND="memory",QT_QPA_PLATFORM="wayland",GDK_BACKEND="wayland")
if password: env["GAUSS_QA_PASSWORD"]="yes"
if sys.argv[2:]:
    env["GAUSS_TEST_GEOMETRY"]=sys.argv[2].removesuffix("-safe")
def script(name,body):
    path=d/name
    path.write_text("#!/bin/bash\nset -eu\ncd \"$HOME\"\n"+body)
    path.chmod(0o700)
script("ime",'''export WAYLAND_DEBUG=client
exec ./gauss --keyboard >>ime.log 2>&1
''')
script("client",'''test "$WAYLAND_DISPLAY" = gauss-test
test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
wayland-info > registry.log
if [[ ${GAUSS_TEST_GEOMETRY:-} = reopen ]]; then
    for target in editor again last; do
        WAYLAND_DEBUG=client zenity --entry --title="Gauss isolated $target" --text="Gauss test" >"$target.result" 2>"$target.log" &
        editor_pid=$!
        sleep 2
        WAYLAND_DEBUG=client ./driver >>driver.log 2>&1
        sleep 0.4
        kill "$editor_pid"
        wait "$editor_pid" || test "$?" = 143
        sleep 0.3
    done
    exit 0
fi
if [[ ${GAUSS_TEST_GEOMETRY:-} = kwrite ]]; then
    touch "$HOME/document.txt"
    WAYLAND_DEBUG=client unshare -Urn kwrite "$HOME/document.txt" >result.log 2>editor.log &
elif [[ ${GAUSS_TEST_GEOMETRY:-} = qt ]]; then
    WAYLAND_DEBUG=client kdialog --title "Gauss Qt test" --inputbox "Gauss isolated field" >result.log 2>editor.log &
else
    if test "${GAUSS_QA_PASSWORD:-}" = yes; then
        WAYLAND_DEBUG=client python3 - >result.log 2>editor.log <<'SECRET' &
import gi
gi.require_version("Gtk","4.0")
from gi.repository import Gtk, GLib
win=Gtk.Window()
entry=Gtk.Entry()
entry.set_visibility(False)
entry.set_input_purpose(Gtk.InputPurpose.PASSWORD)
win.set_child(entry)
win.present()
entry.grab_focus()
GLib.MainLoop().run()
SECRET
    else
        WAYLAND_DEBUG=client zenity --entry --title="Gauss isolated field" --text="Gauss test" >result.log 2>editor.log &
    fi
fi
sleep 4
busctl --user introspect org.kde.KWin /VirtualKeyboard >vk.log || true
WAYLAND_DEBUG=client ./driver >driver.log 2>&1
sleep 0.3
WAYLAND_DEBUG=client zenity --entry --title="Gauss second field" --text="Empty" >second-result.log 2>second.log &
sleep 1.5
if [[ ${GAUSS_TEST_GEOMETRY:-} = edit || ${GAUSS_TEST_GEOMETRY:-} = qt ]]; then
    GAUSS_TEST_GEOMETRY=reopen ./driver
    sleep 0.3
fi
''')
kwin=["kwin_wayland","--no-lockscreen","--no-global-shortcuts","--no-kactivities","--socket","gauss-test","--width","1280","--height","800","--inputmethod",str(d/"ime"),"--exit-with-session",str(d/"client")]
if sys.argv[2:]==["compact"]:
    kwin[kwin.index("--width")+1]="360"
    kwin[kwin.index("--height")+1]="300"
if not x11:
    kwin.append("--virtual")
args=["dbus-run-session","--"]+kwin
if x11:
    script("preview",'''./gauss --preview &
app=$!
trap 'kill "$app" 2>/dev/null || true' EXIT
sleep 3
xwininfo -root -tree >tree.log
id=$(xdotool search --onlyvisible --pid "$app" --class gauss-keyboard | head -1)
test -n "$id"
cp fb/Xvfb_screen0 initial.xwd
xdotool mousemove --window "$id" 50 250 click 1
sleep 1
cp fb/Xvfb_screen0 clicked.xwd
xdotool mousemove --window "$id" 75 170 click 1
sleep 0.5
cp fb/Xvfb_screen0 candidate.xwd
xdotool mousemove --window "$id" 785 35 click 1
sleep 0.5
kill "$app"
wait "$app" || test "$?" = 143
./gauss --settings &
app=$!
sleep 2
id=$(xdotool search --onlyvisible --pid "$app" --class gauss-keyboard | head -1)
test -n "$id"
cp fb/Xvfb_screen0 settings.xwd
xdotool mousemove --window "$id" 275 135 click 1
sleep 0.5
xdotool mousemove --window "$id" 550 135 click 1
sleep 0.5
cp fb/Xvfb_screen0 toggled.xwd
''')
    if sys.argv[2]=="phone":
        script("preview",'''for mode in preview settings; do
    ./gauss --"$mode" &
    app=$!
    sleep 3
    id=$(xdotool search --sync --onlyvisible --pid "$app" --class gauss-keyboard | head -1)
    test -n "$id"
    xdotool windowsize "$id" 360 300
    sleep 1
    xwininfo -id "$id" >"$mode.log"
    grep -q "Width: 360" "$mode.log" && grep -q "Height: 300" "$mode.log" || exit 1
    cp fb/Xvfb_screen0 "$mode.xwd"
    kill "$app"
    wait "$app" || test "$?" = 143
done
''')
    if sys.argv[2] in ("xim","symbols"):
        script("preview",'''./gauss --keyboard-x11 &
app=$!
trap 'kill "$app" 2>/dev/null || true' EXIT
sleep 1
xprop -root XIM_SERVERS | tee server.log | grep -q "@server=gauss" || exit 1
LANG=ko_KR.UTF-8 XMODIFIERS=@im=gauss python3 -u - >committed 2>client.log <<'PYX' &
import ctypes as c
import locale, os, sys
locale.setlocale(locale.LC_ALL, "")
x=c.CDLL("libX11.so.6")
ptr=c.c_void_p
for fn in ["XOpenDisplay","XOpenIM","XCreateIC","XSetLocaleModifiers"]:
    getattr(x,fn).restype=ptr
if not x.XSupportsLocale() or not x.XSetLocaleModifiers(b""):
    raise RuntimeError("unsupported locale")
d=ptr(x.XOpenDisplay(None))
if not d: raise RuntimeError("no display")
window=x.XCreateSimpleWindow(d,x.XDefaultRootWindow(d),1000,100,320,120,0,0,0)
x.XSelectInput(d,window,1|(1<<21))
x.XMapWindow(d,window)
x.XSync(d,0)
im=ptr(x.XOpenIM(d,None,None,None))
if not im: raise RuntimeError("XOpenIM failed")
ic=ptr(x.XCreateIC(im,b"inputStyle",c.c_ulong(8|0x400),b"clientWindow",c.c_ulong(window),b"focusWindow",c.c_ulong(window),None))
if not ic: raise RuntimeError("XCreateIC failed")
x.XSetInputFocus(d,window,2,0)
x.XSetICFocus(ic)
x.XSync(d,0)
open("focused","w").close()
e=(c.c_long*24)()
while True:
    x.XNextEvent(d,e)
    if x.XFilterEvent(e,0): continue
    kind=c.cast(e,c.POINTER(c.c_int))[0]
    if kind==10: raise RuntimeError("focus lost")
    if kind!=2: continue
    b=c.create_string_buffer(512)
    status=c.c_int()
    n=x.Xutf8LookupString(ic,e,b,512,None,c.byref(status))
    if n<0 or n>512: raise RuntimeError("invalid result")
    print(n,status.value,b.raw[:n],file=sys.stderr)
    os.write(1,b.raw[:n])
PYX
client=$!
trap 'kill "$app" "$client" 2>/dev/null || true' EXIT
sleep 1
xwininfo -root -tree >tree.log
cp fb/Xvfb_screen0 input.xwd
test -f focused
id=$(xdotool search --onlyvisible --pid "$app" --class gauss-keyboard | head -1)
test -n "$id"
if test -f points; then
    points=$(cat points)
elif test "$GAUSS_TEST_GEOMETRY" = symbols; then
    points="700:30 110:80 35:140"
else
    points="52:140 194:305 460:196 762:196 158:196 324:140 762:245 358:196 460:305"
fi
for point in $points; do
    if test "$point" = 70:120; then cp fb/Xvfb_screen0 candidates.xwd; fi
    xdotool mousemove --window "$id" "${point%:*}" "${point#*:}" click 1
    sleep 0.25
    if test "$point" = 110:80; then cp fb/Xvfb_screen0 symbols.xwd; fi
done
sleep 0.5
cp fb/Xvfb_screen0 result.xwd
kill -0 "$client"
if test -f expected; then
    cmp expected committed
elif test "$GAUSS_TEST_GEOMETRY" = symbols; then
    test ! -s committed
else
    printf 'q한글 ' | cmp - committed
fi
''')
    args=["xvfb-run","-a","-s",f"-screen 0 1400x960x24 -nolisten tcp -fbdir {d}/fb","dbus-run-session","--",str(d/"preview")]
if monitor:
    env["DBUS_SYSTEM_BUS_ADDRESS"]="unix:path="+str(d/"runtime/session-fixture")
    if monitor=="locked": (d/"locked").touch()
    if monitor!="unknown":
        fixture=Path(__file__).with_name("session_fixture.py").resolve(strict=True)
        (d/"session_fixture.py").symlink_to(fixture)
        script("testbus",'''dbus-daemon --session --nofork --address="$DBUS_SYSTEM_BUS_ADDRESS" &
bus=$!
sleep 0.2
python3 session_fixture.py >probes.log &
mock=$!
trap 'kill "$mock" "$bus"' EXIT
sleep 0.3
loginctl show-session self -p LockedHint -p Seat >login.log
grep -q "Seat=qa" login.log
"$@"
''')
        args=[str(d/"testbus"),*args]
with (d/"run.log").open("w") as log:
    p=sp.run(["timeout","-k","2","16",*args],cwd=d,env=env,stdout=log,stderr=sp.STDOUT)
print("status",p.returncode)
if p.returncode:
    sys.exit(p.returncode)
if monitor in ("locked","unlocked"):
    if ("LockedHint=yes" if monitor=="locked" else "LockedHint=no") not in (d/"login.log").read_text():
        sys.exit("Incorrect fixture lock state")
    if (d/"probes.log").read_text().count("probe")<2:
        sys.exit("Monitor fixture not consulted by Gauss")
if not x11:
    ime=(d/"ime.log").read_text()
    editor=(d/"editor.log").read_text()
    def require(value,reason):
        if not value:
            sys.exit(reason)
    require("zwp_input_method_v1" not in (d/"registry.log").read_text(),"IME advertised to test editor")
    require(any("bind(" in line and "zwp_input_method_v1" in line for line in ime.splitlines()),"No IME bind")
    require(any("zwp_input_method_v1" in line and ".activate(" in line for line in ime.splitlines()),"No activated target")
    if password or monitor=="locked":
        if password:
            require(".content_type(192, 8)" in ime, "Missing password signal")
        require(".preedit_string(" not in ime, "Restricted preedit")
        raw=[line.split('.commit_string("',1)[1].split('"',1)[0] for line in editor.splitlines() if '.commit_string("' in line]
        require("".join(raw)=="njhknあ", "Restricted input must be literal only")
        print("Literal input only; no preedit or conversion")
        sys.exit(0)
    if locale_id:
        expected=cases[locale_id]
        require(f'commit_string("{expected}")' in editor,"Conversion not committed")
        require(f'set_surrounding_text("{expected}", 6, 6)' in editor,"Wrong editor result")
        print("Verified GTK",locale_id,expected)
        sys.exit(0)
    if sys.argv[2:] == ["reopen"]:
        require(ime.count(".activate(")>=3 and ime.count(".deactivate(")>=2, "Missing reactivation")
        for log in ("editor.log","again.log","last.log"):
            require('set_surrounding_text("q", 1, 1)' in (d/log).read_text(), "Missing q after reactivation")
        print("Three independent targets accepted q after two focus losses")
        sys.exit(0)
    if sys.argv[2:] in [["select"],["select-safe"],["cancel"],["drop"]]:
        require('set_surrounding_text("abc", 3, 3)' in editor, "Initial abc missing")
        values=[x for x in editor.splitlines() if 'set_surrounding_text(' in x]
        touch=[line for line in ime.splitlines() if "wl_touch#" in line or "wl_touch@" in line]
        require(sum(".down(" in line for line in touch)>=2 and any(".motion(" in line for line in touch), "No two-touch movement")
        if sys.argv[2] in ("cancel","drop"):
            require(any(".cancel(" in line for line in touch), "Missing compositor cancellation")
        if sys.argv[2]=="select":
            require('set_surrounding_text("abc", 1, 3)' in values[-1], "Expected selection of bc")
        else:
            require('set_surrounding_text("abc", 3, 3)' in values[-1], "Guarded gesture changed text or cursor")
        print("Verified touch",sys.argv[2])
        sys.exit(0)
    if sys.argv[2:] in [["kwrite"],["hold"],["hold-touch"]]:
        expected="q" if sys.argv[2]=="kwrite" else "1"
        values=[line for line in editor.splitlines() if "set_surrounding_text(" in line]
        require(values and f'set_surrounding_text("{expected}", 1, 1)' in values[-1], "Missing editor result: "+expected)
        print("Verified",sys.argv[2],expected)
        sys.exit(0)
    if sys.argv[2:] == ["hide"]:
        require('set_surrounding_text("qer", 3, 3)' in editor and 'commit_string("w")' not in editor, "Hidden input leaked or failed to resume")
        print("Hide/show twice suppressed both w presses")
        sys.exit(0)
    if sys.argv[2:] == ["touch"]:
        require(".get_touch(" in ime and "wl_touch#" in ime and ".down(" in ime,"No compositor touch")

        require("touch_down(" in (d/"driver.log").read_text(), "Missing touch driver")
        require('set_surrounding_text("q", 1, 1)' in editor, "No actual q from touch")
        print("Touch q reached editor")
        sys.exit(0)
    if sys.argv[2:] in [["edit"],["qt"],["edit-safe"],["qt-safe"]]:
        fresh=(d/"second.log").read_text()
        require("set_surrounding_text(\"q\", 1, 1)" in fresh, "No fresh q after chord")
        from_keyboard=[line for line in editor.splitlines() if "wl_keyboard" in line and ".key(" in line]
        require(sum(", 29, 1)" in e for e in from_keyboard) == sum(", 29, 0)" in e for e in from_keyboard), "Unbalanced Control key events")
        print("Fresh field accepted q, Control events balanced")
        require('set_surrounding_text("qw", 2, 2)' in editor,"No qw")
        require('set_surrounding_text("q", 1, 1)' in editor.split('set_surrounding_text("qw", 2, 2)')[-1],"Backspace failed")
        require('set_surrounding_text("qe", 2, 2)' in editor, "No insertion after Backspace")
        if sys.argv[2].endswith("-safe"):
            require("set_surrounding_text(\"qer\", 3, 3)" in editor, "Unexpected key injection")
            require(not any(".keysym(" in l and ", 65288," not in l for l in ime.splitlines()), "Unexpected shortcut keysym")
            print("Shortcut refused safely; not a successful shortcut")
            sys.exit(0)
        require(any('set_surrounding_text("qe", '+direction+')' in editor for direction in ("0, 2","2, 0")),"No actual selection")
        require('set_surrounding_text("r", 1, 1)' in editor,"Ctrl+A replacement failed")
        print("Verified editor deletion and Ctrl+A replacement")
        sys.exit(0)
    require(any("zwp_text_input_v3" in line and ".enable(" in line for line in editor.splitlines()),"No editor text input")
    if sys.argv[2:]==["compact"]:
        require(any("layer_surface" in line and ".configure(" in line and ", 360, 300)" in line for line in ime.splitlines()),"Wrong compact layer size")
    require("get_layer_surface(" in ime and "ack_configure(" in ime,"No layer surface")
    require('commit_string(' in ime and 'commit_string("q")' in editor, "Missing q commit in test editor")
    require('set_surrounding_text("q", 1, 1)' in editor, "Editor did not retain q")
    require('preedit_string("한글"' in editor and 'set_surrounding_text("q한글 ", 8, 8)' in editor, "Missing Hangul preedit / final surrounding text")
    second=(d/"second.log").read_text()
    require("preedit_string(\"ㅎ\"" in editor.split('set_surrounding_text("q한글 ", 8, 8)')[-1], "No pending syllable")
    require("deactivate(" in ime and ".enable()" in second, "No focus change to second entry")
    require('commit_string("' not in second and 'preedit_string("' not in second, "Transferred first field text")
    print("KWin IME registry, activation, Hangul, focus change and layer verified")
else:
    if sys.argv[2]!="x11":
        print("Verified",sys.argv[2])
        sys.exit(0)
    first=(d/"initial.xwd").read_bytes()
    last=(d/"clicked.xwd").read_bytes()
    if not first or first==last:
        sys.exit("No preview framebuffer response")
    settings=json.loads((d/"config/gauss/settings.json").read_text())
    if settings.get("show_suggestions") is not False or settings.get("hide_when_attached") is not True:
        sys.exit("Quick settings toggles did not persist")
    print("Quick settings persisted. Inspect clicked.xwd and candidate.xwd for candidate acceptance.")
