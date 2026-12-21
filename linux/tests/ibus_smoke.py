"""Drives the Tipe IBus engine the way an app and GNOME's popup would, and checks what it
shows and types. Run inside a private IBus (see linux/tests/run_smoke.sh)."""
import sys
import gi
gi.require_version('IBus', '1.0')
from gi.repository import IBus, GLib, Gio

IBus.init()
bus = IBus.Bus()
assert bus.is_connected(), "IBus isn't running"
ctx = bus.create_input_context("tipe-smoke")
ctx.set_capabilities(IBus.Capabilite.AUXILIARY_TEXT | IBus.Capabilite.LOOKUP_TABLE
                     | IBus.Capabilite.FOCUS | IBus.Capabilite.PROPERTY)
events = []
def table(c, t, visible):
    n = t.get_number_of_candidates()
    events.append(("table", visible, [t.get_candidate(i).get_text() for i in range(n)],
                   [t.get_label(i).get_text() for i in range(n)]))
ctx.connect("update-lookup-table", table)
ctx.connect("commit-text", lambda c, t: events.append(("commit", t.get_text())))
ctx.connect("forward-key-event", lambda c, k, kc, s: events.append(("forward", k, s)))
ctx.connect("register-properties", lambda c, p: events.append(("props", p)))
ctx.focus_in()
ctx.set_engine("tipe")
loop = GLib.MainLoop()

def pump(sec):
    GLib.timeout_add(int(sec * 1000), loop.quit)
    loop.run()

def type_text(s):
    for ch in s:
        ctx.process_key_event(ord(ch), 0, 0)
        pump(0.05)
    pump(0.3)

def last_table():
    shown = [e for e in events if e[0] == "table"]
    return shown[-1] if shown else None

conn = Gio.DBusConnection.new_for_address_sync(
    IBus.get_address(),
    Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,
    None, None)

def engine(method, sig, args):
    conn.call_sync("org.freedesktop.IBus.Tipe", "/org/freedesktop/IBus/Engine/Tipe/1",
                   "org.freedesktop.IBus.Engine", method, GLib.Variant(sig, args),
                   None, 0, 2000, None)

pump(1.0)
assert any(e[0] == "props" for e in events), "no Tipe menu registered"

type_text("I go")
t = last_table()
assert t and t[1], f"no popup for 'go': {t}"
assert t[2][:3] == ["いく", "行く", "iku"], t
assert t[3][:3] == ["kana", "kanji", "romaji"], t

events.clear()
engine("CandidateClicked", "(uuu)", (0, 1, 0))
pump(0.5)
backspaces = [e for e in events if e[0] == "forward" and not e[2] & (1 << 30)]
assert len(backspaces) == 2, events
assert ("commit", "いく") in events, events

events.clear()
type_text(". I eat cake.")
t = last_table()
assert t and t[1] and "ケーキ" in t[2][0], t

# A click on a sentence line swaps the whole English sentence for the Japanese.
events.clear()
engine("CandidateClicked", "(uuu)", (0, 1, 0))
pump(0.5)
backspaces = [e for e in events if e[0] == "forward" and not e[2] & (1 << 30)]
assert len(backspaces) == len("I eat cake."), (len(backspaces), events)
assert any(e[0] == "commit" and "ケーキ" in e[1] for e in events), events

# Selected text is glossed straight away; a click replaces the selection.
ctx.set_capabilities(IBus.Capabilite.AUXILIARY_TEXT | IBus.Capabilite.LOOKUP_TABLE
                     | IBus.Capabilite.FOCUS | IBus.Capabilite.PROPERTY
                     | IBus.Capabilite.SURROUNDING_TEXT)
pump(0.2)
events.clear()
ctx.set_surrounding_text(IBus.Text.new_from_string("hello I like cats today"), 17, 6)
pump(0.5)
t = last_table()
assert t and t[1] and "ねこ" in t[2][0], (t, events)
# Letting go of the mouse resets the input method and drops focus for a moment:
# the list comes back.
events.clear()
ctx.reset()
ctx.focus_out()
ctx.focus_in()
pump(0.6)
t = last_table()
assert t and t[1], f"selection list gone after reset and focus out/in: {events}"
events.clear()
engine("CandidateClicked", "(uuu)", (0, 1, 0))
pump(0.5)
assert not any(e[0] in ("forward", "delete") for e in events), events
assert any(e[0] == "commit" and "ねこ" in e[1] for e in events), events
ctx.set_surrounding_text(IBus.Text.new_from_string("hello すき today"), 8, 8)
pump(0.3)

engine("PropertyActivate", "(su)", ("pause", 1))
pump(0.3)
events.clear()
type_text(" cat")
assert not any(e[0] == "table" and e[1] for e in events), f"popup while paused: {events}"
engine("PropertyActivate", "(su)", ("pause", 0))
pump(0.3)
type_text(" dog")
t = last_table()
assert t and t[1] and t[2][0] == "いぬ", t
print("IBus smoke test passed")
