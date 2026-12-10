"""Stop the gateway when the app that started it is gone.

The desktop app stops its gateway on quit, but it cannot do that when it is
killed or crashes. A gateway left behind keeps the port, and the next app
instance then treats it as someone else's server: it is never restarted, so
model and device changes silently stop applying. The app therefore passes its
process id in WHISPR_PARENT_PID and the gateway exits once that process ends.

A gateway started by hand has no WHISPR_PARENT_PID and is never stopped.
"""

import logging
import os
import threading
import time
from collections.abc import Callable

logger = logging.getLogger("whispr.parent_watch")

POLL_INTERVAL_S = 2.0


def process_alive(pid: int) -> bool:
    if pid <= 0:
        return False
    if os.name == "nt":
        return _process_alive_windows(pid)
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True  # exists, owned by another user
    return True


def _process_alive_windows(pid: int) -> bool:
    # os.kill(pid, 0) terminates the process on Windows, so ask the kernel.
    import ctypes
    from ctypes import wintypes

    synchronize = 0x0010_0000
    wait_timeout = 0x0000_0102
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel32.OpenProcess.restype = wintypes.HANDLE
    kernel32.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
    kernel32.WaitForSingleObject.restype = wintypes.DWORD
    kernel32.CloseHandle.argtypes = [wintypes.HANDLE]

    handle = kernel32.OpenProcess(synchronize, False, pid)
    if not handle:
        # Access denied means the process exists; anything else, that it does not.
        return ctypes.get_last_error() == 5
    try:
        return kernel32.WaitForSingleObject(handle, 0) == wait_timeout
    finally:
        kernel32.CloseHandle(handle)


def parent_pid() -> int | None:
    raw = os.environ.get("WHISPR_PARENT_PID", "").strip()
    if not raw.isdigit() or int(raw) <= 0:
        return None
    return int(raw)


def watch(
    pid: int,
    on_gone: Callable[[], None],
    interval_s: float = POLL_INTERVAL_S,
    alive: Callable[[int], bool] = process_alive,
) -> None:
    """Block until the process is gone, then call on_gone once."""
    while alive(pid):
        time.sleep(interval_s)
    on_gone()


def _exit_gateway() -> None:
    logger.warning("the app that started this gateway is gone; stopping")
    # No graceful shutdown: a model load or a download may be holding the
    # event loop's worker threads for minutes.
    os._exit(0)


def start() -> threading.Thread | None:
    """Start the watcher thread when WHISPR_PARENT_PID is set."""
    pid = parent_pid()
    if pid is None:
        return None
    thread = threading.Thread(
        target=watch, args=(pid, _exit_gateway), name="whispr-parent-watch", daemon=True
    )
    thread.start()
    return thread
