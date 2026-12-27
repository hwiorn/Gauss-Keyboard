"""Only for nested.py's private D-Bus; never a real system service."""
import os
from pathlib import Path
import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

root=Path.cwd()
address=os.environ["DBUS_SYSTEM_BUS_ADDRESS"]
if root.parent!=Path("/tmp") or not root.name.startswith("gauss-nested-") or address!="unix:path="+str(root/"runtime/session-fixture"):
    raise SystemExit("private fixture bus required")
DBusGMainLoop(set_as_default=True)
connection=dbus.bus.BusConnection(address)
name=dbus.service.BusName("org.freedesktop.login1",bus=connection,do_not_queue=True)
class Session(dbus.service.Object):
    @dbus.service.method("org.freedesktop.DBus.Properties",in_signature="s",out_signature="a{sv}")
    def GetAll(self,interface):
        locked=(root/"locked").exists()
        print("probe",interface,locked,flush=True)
        return dict(Active=dbus.Boolean(True),LockedHint=dbus.Boolean(locked),Class="user",Seat=dbus.Struct(("qa",dbus.ObjectPath("/seat/qa")),signature="so"))

class Manager(dbus.service.Object):
    @dbus.service.method("org.freedesktop.login1.Manager",in_signature="s",out_signature="o")
    def GetSession(self,identifier):
        return "/org/freedesktop/login1/session/self"

manager=Manager(name,"/org/freedesktop/login1")
session=Session(name,"/org/freedesktop/login1/session/self")
GLib.MainLoop().run()
