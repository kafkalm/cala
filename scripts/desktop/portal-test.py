"""Protocol peer on linux-check's private D-Bus. Does not grant real OS keys."""
import os
import subprocess
import sys

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

ROOT = "/org/freedesktop/portal/desktop"
KEYS = "org.freedesktop.portal.GlobalShortcuts"


class Portal(dbus.service.FallbackObject):
    session = None
    bindings = None

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, interface, field):
        if interface in ("org.freedesktop.portal.Request", "org.freedesktop.portal.Session"):
            return dbus.UInt32(1)
        if interface != KEYS or field != "version":
            raise dbus.exceptions.DBusException("no such interface", name="org.freedesktop.DBus.Error.UnknownInterface")
        return dbus.UInt32(2)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return {"version": self.Get(interface, "version")}

    def respond(self, sender, options, body):
        who = sender[1:].replace(".", "_")
        path = f"{ROOT}/request/{who}/{options['handle_token']}"
        def reply():
            message = dbus.lowlevel.SignalMessage(path, "org.freedesktop.portal.Request", "Response")
            message.set_destination(sender)
            message.append(0, body, signature="ua{sv}")
            self.connection.send_message(message)
        GLib.idle_add(reply)
        return path

    @dbus.service.method(KEYS, in_signature="a{sv}", out_signature="o", sender_keyword="sender")
    def CreateSession(self, options, sender=None):
        who = sender[1:].replace(".", "_")
        self.session = f"{ROOT}/session/{who}/{options['session_handle_token']}"
        return self.respond(sender, options, {"session_handle": self.session})

    @dbus.service.method(KEYS, in_signature="oa(sa{sv})sa{sv}", out_signature="o", sender_keyword="sender")
    def BindShortcuts(self, session, shortcuts, window, options, sender=None):
        assert session == self.session
        (key, info), = shortcuts
        assert key == "bot" and info["description"]
        assert info["preferred_trigger"] == "CTRL+SHIFT+k"
        self.bindings = dbus.Array([(key, {"description": info["description"],
                                          "trigger_description": "Ctrl+Shift+K"})], signature="(sa{sv})")
        print("PASS XDG bind CTRL+SHIFT+k", flush=True)
        return self.respond(sender, options, {"shortcuts": self.bindings})

    @dbus.service.signal(KEYS, signature="osta{sv}")
    def Activated(self, session, key, timestamp, options):
        pass

    @dbus.service.signal(KEYS, signature="oa(sa{sv})")
    def ShortcutsChanged(self, session, bindings):
        pass

    @dbus.service.method("org.cala.Test", in_signature="s")
    def Emit(self, event):
        assert self.bindings
        if event in ("off", "on"):
            self.ShortcutsChanged(self.session, self.bindings if event == "on" else [])
        else:
            assert event in ("foreign", "activate")
            self.Activated(self.session + ("/other" if event == "foreign" else ""), "bot", 0, {})


if __name__ == "__main__":
    assert os.environ["CALA_TEST_PURE_WAYLAND"] == "1"
    DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus()
    name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus=bus, do_not_queue=True)
    service = Portal(bus, ROOT)
    loop = GLib.MainLoop()
    driver = subprocess.Popen(sys.argv[1:])
    def done():
        if driver.poll() is None:
            return True
        loop.quit()
        return False
    GLib.timeout_add(100, done)
    loop.run()
    sys.exit(driver.wait())

