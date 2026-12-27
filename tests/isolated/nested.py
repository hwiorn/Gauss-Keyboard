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
x11 requires Xvfb + xdotool for preview only.
legacy uses baseline ca1ba968 coordinates, regression reproduces its y604
candidate-row jump. Default expects a separate reserved candidate row,
identical Y for q and r before and after suggestions. Evidence goes in
the printed private temporary directory. No regular display is inherited.
"""
from pathlib import Path
import subprocess as sp
import sys
import tempfile

binary = Path(sys.argv[1]).resolve(strict=True)
if sys.argv[2:] not in [[],["x11"],["legacy"],["regression"],["edit"],["qt"],["reopen"],["touch"],["hide"],["edit-safe"],["qt-safe"]]:
    sys.exit("usage: nested.py /path/to/gauss-keyboard [x11|legacy|regression|edit|qt|reopen|touch|hide|edit-safe|qt-safe]")
x11 = sys.argv[2:] == ["x11"]
d = Path(tempfile.mkdtemp(prefix="gauss-nested-",dir="/tmp"))
print(d,flush=True)
(d/"runtime").mkdir(mode=0o700)
(d/"fb").mkdir()
(d/"config/gauss").mkdir(parents=True)
(d/"config/gauss/settings.json").write_text('{"languages":["en","ko"],"voice_enabled":false}')
(d/"gauss").symlink_to(binary)
if not x11:
    (d/"driver").symlink_to(binary.with_name("gauss-isolated-click").resolve(strict=True))
env=dict(HOME=str(d),XDG_RUNTIME_DIR=str(d/"runtime"),XDG_CONFIG_HOME=str(d/"config"),XDG_STATE_HOME=str(d/"state"),XDG_DATA_HOME=str(d/"data"),XDG_CACHE_HOME=str(d/"cache"),PATH="/usr/bin:/bin",LANG="C.UTF-8",LIBGL_ALWAYS_SOFTWARE="1",VK_DRIVER_FILES="/usr/share/vulkan/icd.d/lvp_icd.x86_64.json",GSETTINGS_BACKEND="memory",QT_QPA_PLATFORM="wayland",GDK_BACKEND="wayland")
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
if [[ ${GAUSS_TEST_GEOMETRY:-} = qt ]]; then
    WAYLAND_DEBUG=client kdialog --title "Gauss Qt test" --inputbox "Gauss isolated field" >result.log 2>editor.log &
else
    WAYLAND_DEBUG=client zenity --entry --title="Gauss isolated field" --text="Gauss test" >result.log 2>editor.log &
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
''')
    args=["xvfb-run","-a","-s",f"-screen 0 1400x960x24 -nolisten tcp -fbdir {d}/fb","dbus-run-session","--",str(d/"preview")]
with (d/"run.log").open("w") as log:
    p=sp.run(["timeout","-k","2","16",*args],cwd=d,env=env,stdout=log,stderr=sp.STDOUT)
print("status",p.returncode)
if p.returncode:
    sys.exit(p.returncode)
if not x11:
    ime=(d/"ime.log").read_text()
    editor=(d/"editor.log").read_text()
    def require(value,reason):
        if not value:
            sys.exit(reason)
    require("zwp_input_method_v1" not in (d/"registry.log").read_text(),"IME advertised to test editor")
    require(any("bind(" in line and "zwp_input_method_v1" in line for line in ime.splitlines()),"No IME bind")
    require(any("zwp_input_method_v1" in line and ".activate(" in line for line in ime.splitlines()),"No activated target")
    if sys.argv[2:] == ["reopen"]:
        require(ime.count(".activate(")>=3 and ime.count(".deactivate(")>=2, "Missing reactivation")
        for log in ("editor.log","again.log","last.log"):
            require('set_surrounding_text("q", 1, 1)' in (d/log).read_text(), "Missing q after reactivation")
        print("Three independent targets accepted q after two focus losses")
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
    first=(d/"initial.xwd").read_bytes()
    last=(d/"clicked.xwd").read_bytes()
    if not first or first==last:
        sys.exit("No preview framebuffer response")
    print("Isolated click changed framebuffer; inspect title to confirm q")
