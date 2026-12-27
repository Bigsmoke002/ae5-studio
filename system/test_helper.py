#!/usr/bin/env python3
"""Prüft den Helfer ohne Karte: schickt er dem DSP genau das, was der Kernel-Treiber schicken würde?"""
import importlib.machinery
import importlib.util
import os
import struct
import subprocess
import sys
from pathlib import Path

sys.dont_write_bytecode = True
path = str(Path(__file__).with_name("ae5-helper"))
loader = importlib.machinery.SourceFileLoader("helper", path)
h = importlib.util.module_from_spec(importlib.util.spec_from_loader("helper", loader))
loader.exec_module(h)


def driver_words(module, request, value):
    """make_scp_header() und dspio_write() aus ca0132.c: je Wort zwei Befehle an Knoten 0x16"""
    out = []
    for w in ((1 & 0x1F) << 27 | (request & 0x7F) << 17 | 0x20 << 8 | module, struct.unpack("<I", struct.pack("<f", value))[0]):
        out += [0x16 << 20 | 0x000 << 8 | w & 0xFFFF, 0x16 << 20 | 0x100 << 8 | w >> 16]
    return out


class Card:
    """Nachgestellte Karte. Merkt sich alles, was auf den Bus ginge."""

    def __init__(self, busy=0, dead=False):
        self.sent, self.locked, self.open, self.busy, self.dead = [], 0, {}, busy, dead

    def ioctl(self, fd, code, buf):
        name = self.open[fd]
        if code == h.ELEM_LIST:
            assert "controlC" in name and len(buf) == 80
            struct.pack_into("=II", buf, 8, 73, 73)
        elif code == h.ELEM_LOCK:
            assert "controlC" in name and len(buf) == 64
            self.locked += 1
        else:
            assert code == h.VERB_IOCTL and "hwC" in name and self.locked, "Regler müssen vorher festgehalten sein"
            v = struct.unpack_from("=I", buf)[0]
            # hwdep.c: Knoten = v >> 24, Befehl = v >> 8 & 0xffff (der Kernel erlaubt 12 Bit), Wert = v & 0xff
            node, verb, parm = v >> 24, v >> 8 & 0xFFFF, v & 0xFF
            assert verb <= 0xFFF
            answer = 0
            if verb == 0xF01:
                answer = 1 if self.dead else 3
            elif self.busy:
                self.busy -= 1
                answer = 1
            else:
                self.sent.append(node << 20 | verb << 8 | parm)
            struct.pack_into("=I", buf, 4, answer)


def with_card(card, run):
    keep = h.os.open, h.os.close, h.os.listdir, h.read, h.fcntl.ioctl
    n = iter(range(1000, 2000))

    def fake_open(p, flags):
        fd = next(n)
        card.open[fd] = p
        return fd

    def fake_close(fd):
        if "controlC" in card.open.pop(fd):
            card.locked = 0

    h.os.open, h.os.close = fake_open, fake_close
    h.os.listdir = lambda p: ["card2", "power"]
    h.read = lambda p: "0x11020011"
    h.fcntl.ioctl = card.ioctl
    try:
        run()
    finally:
        h.os.open, h.os.close, h.os.listdir, h.read, h.fcntl.ioctl = keep
    assert not card.open and not card.locked, "Geräte müssen wieder zu sein"


for target, value in ((h.MONITOR, 1.0), (h.MONITOR, 0.0), (h.MIC_ROUTE, 1.0)):
    for busy in (0, 3):
        c = Card(busy)
        with_card(c, lambda: h.dsp_set("0000:09:00.0", target, value))
        assert c.sent == driver_words(*target, value), (target, value, busy, [hex(x) for x in c.sent])

c = Card(dead=True)
try:
    with_card(c, lambda: h.dsp_set("0000:09:00.0", h.MONITOR, 1.0))
except SystemExit as e:
    assert "antwortet nicht" in str(e) and not c.sent
else:
    raise AssertionError("Eine tote Karte muss einen Fehler geben")

# Reihenfolge: an, warten bis die Eingabe zugeht, aus, Aufnahmeweg wieder herstellen
log = []
h.find, h.memory_on, h.time.sleep = lambda: "0000:09:00.0", lambda b: True, lambda s: None
h.dsp_set = lambda b, t, v: log.append((t, v))
r, w = os.pipe()
os.close(w)
keep = os.dup(0)
os.dup2(r, 0)
with open(os.devnull, "w") as lock:
    h.mic_monitor(lock)
os.dup2(keep, 0)
assert log == [(h.MONITOR, 1.0), (h.MONITOR, 0.0), (h.MIC_ROUTE, 1.0)], log

for bad in ([], ["mic-monitor", "x"], ["dsp"], ["recover", "0000:00:00.0; rm"]):
    assert subprocess.run([sys.executable, "-I", path, *bad], capture_output=True).returncode != 0, bad
print("Helfer in Ordnung")
