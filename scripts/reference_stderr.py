"""Keep redirected caller stderr behind a terminal for the bundled macOS host."""
import contextlib
import errno
import os
import select
import signal
import sys
import time

POLL_SECONDS = 0.1
DRAIN_SECONDS = 1.0
READY_SECONDS = 5.0


def _close_except(kept):
    try:
        descriptors = [int(name) for name in os.listdir('/dev/fd') if name.isdigit()]
    except OSError:
        import resource
        limit = resource.getrlimit(resource.RLIMIT_NOFILE)[1]
        if limit == resource.RLIM_INFINITY:
            limit = os.sysconf('SC_OPEN_MAX')
        boundaries = [-1, *sorted(kept), limit]
        for left, right in zip(boundaries, boundaries[1:]):
            os.closerange(left + 1, right)
        return
    for descriptor in descriptors:
        if descriptor not in kept:
            try:
                os.close(descriptor)
            except OSError as error:
                if error.errno != errno.EBADF:
                    raise


def _write_all(descriptor, data):
    while data:
        count = os.write(descriptor, data)
        if count == 0:
            raise OSError(errno.EIO, 'stderr destination accepted no bytes')
        data = data[count:]


def _drain(parent, master, sink, ready, stop):
    _close_except({master, sink, ready, stop})
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    signal.signal(signal.SIGHUP, signal.SIG_IGN)
    parent_gone = None

    def check_owner(_signum=None, _frame=None):
        nonlocal parent_gone, stop
        if stop is not None:
            try:
                command = os.read(stop, 1)
            except BlockingIOError:
                command = None
            if command == b'S':
                os._exit(0)
            if command == b'':
                os.close(stop)
                stop = None
        if os.getppid() != parent:
            if parent_gone is None:
                parent_gone = time.monotonic()
            elif time.monotonic() - parent_gone >= DRAIN_SECONDS:
                os._exit(0)

    signal.signal(signal.SIGALRM, check_owner)
    signal.setitimer(signal.ITIMER_REAL, POLL_SECONDS, POLL_SECONDS)
    _write_all(ready, b'R')
    os.close(ready)
    sink_available = True
    while True:
        check_owner()
        readable, _, _ = select.select([master], [], [], POLL_SECONDS)
        if not readable:
            if parent_gone is not None:
                return
            continue
        try:
            data = os.read(master, 65536)
        except OSError as error:
            if error.errno == errno.EIO:
                return
            raise
        if not data:
            return
        if sink_available:
            try:
                _write_all(sink, data)
            except OSError:
                # Continue draining so a failed destination does not block the app's diagnostics.
                sink_available = False


class _Capture:
    def __init__(self, worker, saved, stop, inheritable):
        self.worker = worker
        self.saved = saved
        self.stop = stop
        self.inheritable = inheritable

    def close(self):
        try:
            os.dup2(self.saved, 2, inheritable=self.inheritable)
        finally:
            os.close(self.saved)
            try:
                _write_all(self.stop, b'S')
            except BrokenPipeError:
                pass
            finally:
                os.close(self.stop)
                try:
                    os.waitpid(self.worker, 0)
                except ChildProcessError:
                    pass


def _open_capture():
    import termios
    import tty

    descriptors = set()
    worker = None
    saved = None
    try:
        sys.stderr.flush()
        inheritable = os.get_inheritable(2)
        saved = os.dup(2)
        descriptors.add(saved)
        master, slave = os.openpty()
        descriptors.update((master, slave))
        tty.setraw(slave, termios.TCSANOW)
        ready_read, ready_write = os.pipe()
        stop_read, stop_write = os.pipe()
        descriptors.update((ready_read, ready_write, stop_read, stop_write))
        os.set_blocking(stop_read, False)
        parent = os.getpid()
        worker = os.fork()
        if worker == 0:
            try:
                _drain(parent, master, saved, ready_write, stop_read)
            except BaseException:
                os._exit(1)
            os._exit(0)
        for descriptor in (master, ready_write, stop_read):
            os.close(descriptor)
            descriptors.remove(descriptor)
        readable, _, _ = select.select([ready_read], [], [], READY_SECONDS)
        if not readable or os.read(ready_read, 1) != b'R':
            raise OSError('stderr PTY worker did not become ready')
        os.close(ready_read)
        descriptors.remove(ready_read)
        os.dup2(slave, 2)
        os.close(slave)
        descriptors.remove(slave)
        descriptors.clear()
        return _Capture(worker, saved, stop_write, inheritable)
    except BaseException:
        if saved is not None:
            os.dup2(saved, 2, inheritable=inheritable)
        if worker is not None:
            try:
                _write_all(stop_write, b'S')
            except OSError:
                pass
        for descriptor in descriptors:
            try:
                os.close(descriptor)
            except OSError:
                pass
        if worker is not None:
            try:
                os.waitpid(worker, 0)
            except ChildProcessError:
                pass
        raise


@contextlib.contextmanager
def capture_stderr():
    """Preserve exec's PID and caller streams; roll back and reap if exec fails.

    The worker drains stderr only. It exits after parent death even when another
    process retains the PTY slave or the caller stops accepting diagnostic bytes.
    """
    if sys.platform != 'darwin' or os.isatty(2):
        yield None
        return
    capture = _open_capture()
    try:
        yield capture.worker
    finally:
        capture.close()
