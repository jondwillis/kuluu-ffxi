"""Exercise launcher logging with an owned diagnostic executable, never the game."""
import hashlib
import json
import os
from pathlib import Path
import select
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]
RAW = b'stderr\nraw\r\nzero\x00high\xff\n'
C_PROBE = r'''
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/types.h>
#include <unistd.h>
static void put(int fd, const void *data, size_t n) {
    const char *p = data;
    while (n) { ssize_t k = write(fd, p, n); if (k < 0 && errno == EINTR) continue; if (k <= 0) _exit(3); p += k; n -= (size_t)k; }
}
int main(int argc, char **argv) {
    if (argc < 4) return 4;
    if (!isatty(2) && !freopen(argv[2], "w", stderr)) return 5;
    dprintf(1, "APP %ld ERR_TTY %d OUT_TTY %d %s\n", (long)getpid(), isatty(2), isatty(1), argv[3]);
    static const unsigned char raw[] = "stderr\nraw\r\nzero\0high\xff\n";
    put(2, raw, sizeof raw - 1);
    dprintf(2, "BEGIN %s\n", argv[3]);
    if (!strcmp(argv[1], "once")) return 0;
    if (!strcmp(argv[1], "hold")) {
        if (argc != 5) return 6;
        pid_t child = fork();
        if (child < 0) return 7;
        if (!child) { char c; while (read(atoi(argv[4]), &c, 1) < 0 && errno == EINTR) {} _exit(0); }
        dprintf(1, "HOLDER %ld\n", (long)child);
        return 0;
    }
    if (!strcmp(argv[1], "flood")) {
        char bytes[32768]; memset(bytes, 'X', sizeof bytes);
        for (;;) put(2, bytes, sizeof bytes);
    }
    for (;;) { char c; ssize_t n = read(0, &c, 1); if (n <= 0 || c == 'q') return 0; if (c == 'a') dprintf(2, "AFTER %s\n", argv[3]); }
}
'''
SHIM = r'''
import json, os, sys
from pathlib import Path
sys.path.insert(0, sys.argv[1])
import reference_stderr as logging
metadata = Path(sys.argv[4])
record = {'pid': os.getpid()}
real_fork = os.fork
def fork():
    pid = real_fork()
    if pid:
        record['worker'] = pid
        metadata.write_text(json.dumps(record))
    return pid
logging.os.fork = fork
mode = sys.argv[3]
if mode == 'unrelated':
    os.set_inheritable(int(sys.argv[7]), False)
if mode == 'after-dup':
    real_dup = os.dup2
    failed = False
    def dup(source, target, **keywords):
        global failed
        result = real_dup(source, target, **keywords)
        if not failed:
            failed = True
            raise OSError('injected after dup2')
        return result
    logging.os.dup2 = dup
before = os.fstat(2)
inheritable = os.get_inheritable(2)
try:
    with logging.capture_stderr() as worker:
        record['worker'] = worker
        record['stderr_tty'] = os.isatty(2)
        metadata.write_text(json.dumps(record))
        executable = sys.argv[2] if mode != 'exec-fail' else '/no-such-reference-stderr-probe'
        probe_mode = 'control' if mode == 'unrelated' else mode
        os.execv(executable, [executable, probe_mode, sys.argv[5], sys.argv[6], *sys.argv[7:]])
except OSError:
    after = os.fstat(2)
    record['restored'] = (before.st_dev, before.st_ino, inheritable) == (after.st_dev, after.st_ino, os.get_inheritable(2))
    try:
        os.waitpid(record['worker'], os.WNOHANG)
        record['worker_reaped'] = False
    except ChildProcessError:
        record['worker_reaped'] = True
    metadata.write_text(json.dumps(record))
    os.write(2, b'restored stderr\n')
    sys.exit(23)
'''


def wait_for(predicate, seconds=5):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(.01)
    raise AssertionError('owned diagnostic condition timed out')


def gone(pid):
    if not pid:
        return True
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return True
    return False


@unittest.skipUnless(sys.platform == 'darwin', 'bundled macOS stderr contract')
class ReferenceStderr(unittest.TestCase):
    records = []

    @classmethod
    def setUpClass(cls):
        cls.build = tempfile.TemporaryDirectory(prefix='reference-stderr-probe-')
        cls.probe = Path(cls.build.name) / 'host-log-probe'
        source = Path(cls.build.name) / 'probe.c'
        source.write_text(C_PROBE)
        compiler = shutil.which('clang')
        if not compiler:
            raise unittest.SkipTest('clang is required for the no-game diagnostic')
        cls.command = [compiler, '-std=c11', '-Wall', '-Wextra', '-Werror', '-D_DARWIN_C_SOURCE', str(source), '-o', str(cls.probe)]
        subprocess.run(cls.command, check=True)
        cls.compiler = subprocess.check_output([compiler, '--version'], text=True).strip()
        cls.probe_hash = hashlib.sha256(cls.probe.read_bytes()).hexdigest()
        cls.shim = Path(cls.build.name) / 'launch.py'
        cls.shim.write_text(SHIM)

    @classmethod
    def tearDownClass(cls):
        receipt = os.environ.get('REFERENCE_STDERR_TEST_RECEIPT')
        if receipt:
            Path(receipt).write_text(json.dumps({'compiler': cls.compiler, 'compile_argv': cls.command, 'diagnostic_sha256': cls.probe_hash, 'processes': cls.records}, indent=2) + '\n')
        cls.build.cleanup()

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='reference-stderr-test-')
        self.root = Path(self.temp.name)
        self.shared = self.root / 'fake-global.log'
        self.shared.write_bytes(b'previous log sentinel\n')
        self.probes = []
        self.fds = []

    def tearDown(self):
        for fd in self.fds:
            try:
                os.close(fd)
            except OSError:
                pass
        for probe in self.probes:
            process = probe['process']
            if process.poll() is None:
                process.terminate()
            process.wait(timeout=3)
            metadata = json.loads(probe['metadata'].read_text()) if probe['metadata'].exists() else {}
            worker = metadata.get('worker')
            try:
                wait_for(lambda: gone(worker), 3)
            except AssertionError:
                if worker:
                    os.kill(worker, signal.SIGTERM)
                raise
            self.records.append({'case': self.id(), 'pid': process.pid, 'worker': worker, 'returncode': process.returncode, 'process_reaped': True, 'worker_absent': gone(worker)})
            for stream in (process.stdin, process.stdout):
                if stream:
                    stream.close()
        self.temp.cleanup()

    def start(self, label='alpha', mode='control', stderr=None, extra=(), pass_fds=()):
        runtime = self.root / label
        runtime.mkdir()
        metadata = runtime / 'process.json'
        log = runtime / 'stderr.log'
        owned_sink = log.open('xb') if stderr is None else None
        sink = owned_sink if owned_sink is not None else stderr
        try:
            process = subprocess.Popen([sys.executable, str(self.shim), str(ROOT / 'scripts'), str(self.probe), mode, str(metadata), str(self.shared), label, *map(str, extra)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=sink, bufsize=0, pass_fds=pass_fds, env={'PATH': os.environ.get('PATH', '')})
        finally:
            if owned_sink:
                owned_sink.close()
        probe = {'process': process, 'metadata': metadata, 'log': log}
        self.probes.append(probe)
        wait_for(lambda: metadata.exists())
        return probe

    def line(self, process):
        self.assertTrue(select.select([process.stdout], [], [], 5)[0], 'diagnostic stdout must arrive')
        return process.stdout.readline()

    def metadata(self, probe):
        return json.loads(probe['metadata'].read_text())

    def test_private_concurrent_destinations_and_raw_bytes_keep_exec_identity(self):
        first = self.start()
        self.assertIn(f'APP {first["process"].pid} ERR_TTY 1 OUT_TTY 0 alpha'.encode(), self.line(first['process']))
        wait_for(lambda: first['log'].read_bytes() == RAW + b'BEGIN alpha\n')
        second = self.start('beta')
        self.assertIn(f'APP {second["process"].pid} ERR_TTY 1 OUT_TTY 0 beta'.encode(), self.line(second['process']))
        wait_for(lambda: second['log'].read_bytes() == RAW + b'BEGIN beta\n')
        first['process'].stdin.write(b'a'); first['process'].stdin.flush()
        wait_for(lambda: first['log'].read_bytes() == RAW + b'BEGIN alpha\nAFTER alpha\n')
        self.assertEqual(second['log'].read_bytes(), RAW + b'BEGIN beta\n')
        self.assertEqual(self.shared.read_bytes(), b'previous log sentinel\n')
        for probe in (first, second):
            self.assertEqual(self.metadata(probe)['pid'], probe['process'].pid)
            probe['process'].stdin.write(b'q'); probe['process'].stdin.flush()
            self.assertEqual(probe['process'].wait(timeout=3), 0)

    def test_fixture_reproduces_stock_non_tty_redirection_only_in_private_sentinel(self):
        completed = subprocess.run([str(self.probe), 'once', str(self.shared), 'stock'], stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=True)
        self.assertIn(b'ERR_TTY 0', completed.stdout)
        self.assertEqual(completed.stderr, b'')
        self.assertEqual(self.shared.read_bytes(), RAW + b'BEGIN stock\n')

    def test_exec_failure_restores_destination_and_reaps_worker(self):
        probe = self.start(mode='exec-fail')
        self.assertEqual(probe['process'].wait(timeout=3), 23)
        record = self.metadata(probe)
        self.assertTrue(record['restored'])
        self.assertTrue(record['worker_reaped'])
        self.assertEqual(probe['log'].read_bytes(), b'restored stderr\n')
        self.assertEqual(self.shared.read_bytes(), b'previous log sentinel\n')

    def test_setup_failure_after_dup2_restores_destination_and_reaps_worker(self):
        probe = self.start(mode='after-dup')
        self.assertEqual(probe['process'].wait(timeout=3), 23)
        self.assertTrue(self.metadata(probe)['restored'])
        self.assertTrue(self.metadata(probe)['worker_reaped'])
        self.assertEqual(probe['log'].read_bytes(), b'restored stderr\n')

    def test_existing_terminal_keeps_original_stream_and_spawns_no_worker(self):
        import tty
        master, slave = os.openpty()
        tty.setraw(slave)
        self.fds.extend((master, slave))
        probe = self.start(mode='once', stderr=slave)
        self.assertIn(b'ERR_TTY 1', self.line(probe['process']))
        self.assertEqual(probe['process'].wait(timeout=3), 0)
        self.assertIsNone(self.metadata(probe)['worker'])
        self.assertTrue(select.select([master], [], [], 3)[0])
        self.assertEqual(os.read(master, 65536), RAW + b'BEGIN alpha\n')

    def test_worker_closes_unrelated_descriptor_while_app_is_alive(self):
        read, write = os.pipe()
        self.fds.extend((read, write))
        probe = self.start(mode='unrelated', extra=(write,), pass_fds=(write,))
        self.line(probe['process'])
        os.close(write); self.fds.remove(write)
        self.assertTrue(select.select([read], [], [], 3)[0])
        self.assertEqual(os.read(read, 1), b'')
        self.assertIsNone(probe['process'].poll())
        self.assertFalse(gone(self.metadata(probe)['worker']))

    def test_worker_exits_after_parent_death_despite_held_slave(self):
        read, write = os.pipe()
        self.fds.extend((read, write))
        probe = self.start(mode='hold', extra=(read,), pass_fds=(read,))
        self.line(probe['process'])
        holder = int(self.line(probe['process']).split()[1])
        self.assertEqual(probe['process'].wait(timeout=3), 0)
        wait_for(lambda: gone(self.metadata(probe)['worker']), 3)
        self.assertFalse(gone(holder), 'holder must retain the slave during worker cleanup')
        os.close(write); self.fds.remove(write)
        wait_for(lambda: gone(holder), 3)

    def test_worker_exits_after_parent_death_during_blocked_destination_write(self):
        read, write = os.pipe()
        self.fds.extend((read, write))
        os.set_blocking(write, False)
        filled = 0
        try:
            while True:
                filled += os.write(write, b'X' * 4096)
        except BlockingIOError:
            pass
        os.set_blocking(write, True)
        self.assertGreater(filled, 0, 'the destination pipe must be full before the worker starts')
        probe = self.start(mode='flood', stderr=write)
        self.line(probe['process'])
        self.assertTrue(select.select([read], [], [], 3)[0])
        time.sleep(.2)
        probe['process'].terminate()
        probe['process'].wait(timeout=3)
        wait_for(lambda: gone(self.metadata(probe)['worker']), 3)
        self.assertEqual(self.shared.read_bytes(), b'previous log sentinel\n')

    def test_non_darwin_import_and_noop_do_not_require_termios(self):
        code = '''import builtins, sys\nsys.path.insert(0, sys.argv[1])\nreal = builtins.__import__\ndef load(name, *a, **k):\n if name in ('termios', 'tty'): raise ImportError('unavailable')\n return real(name, *a, **k)\nbuiltins.__import__ = load\nsys.platform = 'linux'\nimport reference_stderr\nwith reference_stderr.capture_stderr() as worker: assert worker is None\nprint('import-ok')\n'''
        result = subprocess.run([sys.executable, '-c', code, str(ROOT / 'scripts')], capture_output=True, check=True)
        self.assertEqual(result.stdout, b'import-ok\n')

        help_code = code + "import runpy\nsys.argv = [sys.argv[1] + '/run-reference.py', '--help']\nrunpy.run_path(sys.argv[0], run_name='__main__')\n"
        result = subprocess.run([sys.executable, '-c', help_code, str(ROOT / 'scripts')], capture_output=True, check=True)
        self.assertIn(b'usage:', result.stdout)


if __name__ == '__main__':
    unittest.main()
