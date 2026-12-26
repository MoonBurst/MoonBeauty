#!/usr/bin/env python3
"""Pick files or a folder with the desktop file chooser (xdg-desktop-portal).

This uses sd-bus through ctypes, so it needs no extra Python modules.
Prints one path per line. Exit codes: 0 picked, 1 cancelled, 2 unavailable.
"""
import ctypes
import glob
import os
import secrets
import sys
from urllib.parse import unquote, urlparse


def load_libsystemd():
    candidates = ["/run/current-system/sw/lib/libsystemd.so.0"]
    candidates += sorted(glob.glob("/nix/store/*-systemd-*/lib/libsystemd.so.0"))
    for path in candidates:
        if os.path.exists(path):
            try:
                return ctypes.CDLL(path)
            except OSError:
                pass
    return None


lib = load_libsystemd()
if lib is None:
    sys.exit(2)

VP = ctypes.c_void_p
CP = ctypes.c_char_p

lib.sd_bus_open_user.argtypes = [ctypes.POINTER(VP)]
lib.sd_bus_open_user.restype = ctypes.c_int
lib.sd_bus_message_read.argtypes = [VP, CP]
lib.sd_bus_message_read.restype = ctypes.c_int
lib.sd_bus_message_enter_container.argtypes = [VP, ctypes.c_char, CP]
lib.sd_bus_message_enter_container.restype = ctypes.c_int
lib.sd_bus_message_exit_container.argtypes = [VP]
lib.sd_bus_message_exit_container.restype = ctypes.c_int
lib.sd_bus_message_peek_type.argtypes = [
    VP,
    ctypes.POINTER(ctypes.c_char),
    ctypes.POINTER(CP),
]
lib.sd_bus_message_peek_type.restype = ctypes.c_int
lib.sd_bus_message_skip.argtypes = [VP, CP]
lib.sd_bus_message_skip.restype = ctypes.c_int


class BusError(ctypes.Structure):
    _fields_ = [
        ("name", ctypes.c_char_p),
        ("message", ctypes.c_char_p),
        ("_need_free", ctypes.c_int),
    ]


HANDLER = ctypes.CFUNCTYPE(
    ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p
)

state = {"done": False, "code": None, "uris": []}


def on_response(msg, _userdata, _error):
    code = ctypes.c_uint32(0)
    lib.sd_bus_message_read(msg, b"u", ctypes.byref(code))
    state["code"] = code.value
    uris = []
    if lib.sd_bus_message_enter_container(msg, ctypes.c_char(b"a"), b"{sv}") > 0:
        while lib.sd_bus_message_enter_container(
            msg, ctypes.c_char(b"e"), b"sv"
        ) > 0:
            key = ctypes.c_char_p()
            lib.sd_bus_message_read(msg, b"s", ctypes.byref(key))
            if key.value == b"uris":
                vtype = ctypes.c_char()
                vcontents = ctypes.c_char_p()
                if (
                    lib.sd_bus_message_peek_type(
                        msg, ctypes.byref(vtype), ctypes.byref(vcontents)
                    )
                    > 0
                    and vcontents.value
                ):
                    if (
                        lib.sd_bus_message_enter_container(
                            msg, ctypes.c_char(b"v"), vcontents.value
                        )
                        > 0
                    ):
                        if (
                            lib.sd_bus_message_enter_container(
                                msg, ctypes.c_char(b"a"), b"s"
                            )
                            > 0
                        ):
                            s = ctypes.c_char_p()
                            while (
                                lib.sd_bus_message_read(msg, b"s", ctypes.byref(s))
                                > 0
                            ):
                                uris.append(s.value.decode())
                            lib.sd_bus_message_exit_container(msg)
                        lib.sd_bus_message_exit_container(msg)
            else:
                lib.sd_bus_message_skip(msg, b"v")
            lib.sd_bus_message_exit_container(msg)
        lib.sd_bus_message_exit_container(msg)
    state["uris"] = uris
    state["done"] = True
    return 0


handler = HANDLER(on_response)

mode = sys.argv[1] if len(sys.argv) > 1 else "files"
directory = 1 if mode == "folder" else 0
multiple = 0 if mode == "folder" else 1
title = (
    "Croc: choose a folder to send"
    if directory
    else "Croc: choose files to send"
)
token = "croc" + secrets.token_hex(8)

bus = ctypes.c_void_p()
if lib.sd_bus_open_user(ctypes.byref(bus)) < 0:
    sys.exit(2)

err = BusError()
reply = ctypes.c_void_p()
r = lib.sd_bus_call_method(
    bus,
    b"org.freedesktop.portal.Desktop",
    b"/org/freedesktop/portal/desktop",
    b"org.freedesktop.portal.FileChooser",
    b"OpenFile",
    ctypes.byref(err),
    ctypes.byref(reply),
    b"ssa{sv}",
    ctypes.c_char_p(b""),
    ctypes.c_char_p(title.encode()),
    ctypes.c_int(3),
    ctypes.c_char_p(b"handle_token"),
    ctypes.c_char_p(b"s"),
    ctypes.c_char_p(token.encode()),
    ctypes.c_char_p(b"multiple"),
    ctypes.c_char_p(b"b"),
    ctypes.c_int(multiple),
    ctypes.c_char_p(b"directory"),
    ctypes.c_char_p(b"b"),
    ctypes.c_int(directory),
)
if r < 0:
    sys.exit(2)

request_path = ctypes.c_char_p()
if lib.sd_bus_message_read(reply, b"o", ctypes.byref(request_path)) < 0:
    sys.exit(2)

slot = ctypes.c_void_p()
r = lib.sd_bus_match_signal(
    bus,
    ctypes.byref(slot),
    b"org.freedesktop.portal.Desktop",
    request_path.value,
    b"org.freedesktop.portal.Request",
    b"Response",
    handler,
    None,
)
if r < 0:
    sys.exit(2)

while not state["done"]:
    r = lib.sd_bus_process(bus, None)
    if r < 0:
        sys.exit(2)
    if state["done"]:
        break
    if r == 0:
        lib.sd_bus_wait(bus, ctypes.c_uint64(100000))

if state["code"] != 0:
    sys.exit(1)

found = False
for uri in state["uris"]:
    parsed = urlparse(uri)
    if parsed.scheme != "file":
        continue
    path = unquote(parsed.path)
    if path:
        print(path)
        found = True
sys.exit(0 if found else 1)
