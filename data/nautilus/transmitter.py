# Nautilus extension for Transmitter.
#
# Adds a top-level context-menu item that passes the selected files to the
# transmitter binary. The binary starts the local server and adds the files to
# the share list. The extension is intentionally small: all UI and transfer
# logic lives in the Rust application.
#
# It supports both the old Nautilus 3.x API and the newer 4.x API. MenuProvider
# methods use *args so the optional window argument of the old API is accepted.

import os
import shutil
import subprocess

import gi

for _nautilus_version in ("4.1", "4.0", "3.0"):
    try:
        gi.require_version("Nautilus", _nautilus_version)
        break
    except ValueError:
        continue

from gi.repository import Gio, GObject, Nautilus

APP_BINARY = "transmitter"

# The extension runs inside Nautilus, outside the Rust application, so it keeps
# its own copy of the single menu label. It follows the same precedence as the
# desktop UI: LANGUAGE, LC_ALL, LC_MESSAGES, LANG, then English.
_MENU_LABELS = {
    "en": "Send via QR...",
    "ru": "Отправить по QR...",
    "zh_CN": "通过二维码发送...",
    "es": "Enviar por QR...",
    "fr": "Envoyer par QR...",
    "de": "Per QR senden...",
}

_LOCALE_ALIASES = {"zh": "zh_CN"}


def _detect_language():
    for variable in ("LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"):
        value = os.environ.get(variable)
        if not value:
            continue
        for part in value.split(":"):
            code = part.strip().split("_", 1)[0]
            code = code.split("-", 1)[0]
            code = code.split(".", 1)[0]
            code = code.split("@", 1)[0].lower()
            code = _LOCALE_ALIASES.get(code, code)
            if code in _MENU_LABELS:
                return code
    return "en"


def _menu_label():
    return _MENU_LABELS[_detect_language()]


class TransmitterExtension(GObject.GObject, Nautilus.MenuProvider):
    def _local_paths(self, files):
        paths = []
        for file_info in files or []:
            try:
                uri = file_info.get_uri()
            except Exception:
                continue
            if not uri.startswith("file://"):
                continue
            path = Gio.File.new_for_uri(uri).get_path()
            if path and os.path.exists(path):
                paths.append(path)
        return paths

    def _launch(self, files):
        paths = self._local_paths(files)
        binary = shutil.which(APP_BINARY)
        if not paths or not binary:
            return
        try:
            subprocess.Popen(
                [binary, *paths],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
        except OSError:
            pass

    def get_file_items(self, *args):
        files = args[-1] if args else []
        if not self._local_paths(files):
            return []
        item = Nautilus.MenuItem(
            name="Transmitter::send_via_qr",
            label=_menu_label(),
        )
        item.connect("activate", lambda _item: self._launch(files))
        return [item]

    def get_background_items(self, *args):
        return []
