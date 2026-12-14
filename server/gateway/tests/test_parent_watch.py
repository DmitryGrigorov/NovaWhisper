import os
import subprocess
import sys

from app import parent_watch


def test_this_process_is_alive():
    assert parent_watch.process_alive(os.getpid())


def test_finished_process_is_not_alive():
    child = subprocess.Popen([sys.executable, "-c", "pass"])
    child.wait()
    assert not parent_watch.process_alive(child.pid)
    assert not parent_watch.process_alive(0)


def test_checking_a_process_does_not_stop_it():
    child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(30)"])
    try:
        assert parent_watch.process_alive(child.pid)
        assert child.poll() is None
    finally:
        child.kill()
        child.wait()


def test_parent_pid_comes_from_the_environment(monkeypatch):
    monkeypatch.delenv("WHISPR_PARENT_PID", raising=False)
    assert parent_watch.parent_pid() is None
    assert parent_watch.start() is None
    for bad in ("", "abc", "0", "-5"):
        monkeypatch.setenv("WHISPR_PARENT_PID", bad)
        assert parent_watch.parent_pid() is None
    monkeypatch.setenv("WHISPR_PARENT_PID", "4321")
    assert parent_watch.parent_pid() == 4321


def test_watch_calls_back_once_the_process_is_gone():
    answers = iter([True, True, False])
    gone = []
    parent_watch.watch(1, lambda: gone.append(True), interval_s=0, alive=lambda _pid: next(answers))
    assert gone == [True]


def test_gateway_exits_when_its_parent_is_gone():
    """End to end: a real gateway process stops after its 'app' has exited."""
    parent = subprocess.Popen([sys.executable, "-c", "pass"])
    parent.wait()
    env = dict(os.environ, WHISPR_PARENT_PID=str(parent.pid), WHISPR_STT_PROVIDER="mock")
    code = (
        "import time\n"
        "from app import parent_watch\n"
        "parent_watch.POLL_INTERVAL_S = 0.05\n"
        "assert parent_watch.start() is not None\n"
        "time.sleep(20)\n"
        "raise SystemExit(3)\n"
    )
    gateway_dir = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    result = subprocess.run([sys.executable, "-c", code], cwd=gateway_dir, env=env, timeout=15)
    assert result.returncode == 0
