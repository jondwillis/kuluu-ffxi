"""Portable Win32 call-contract tests and separately skipped native Windows checks."""

import ctypes
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import Mock, patch

import cargo_provenance as provenance
import cargo_provenance_windows as windows


class WindowsCallContract(unittest.TestCase):
    def kernel(self, attributes=0, file_type=windows.FILE_TYPE_DISK):
        kernel = Mock()
        kernel.CreateFileW.return_value = 123
        kernel.GetFileType.return_value = file_type
        kernel.LockFileEx.return_value = 1
        kernel.CloseHandle.return_value = 1

        def information(handle, kind, pointer, size):
            ctypes.cast(pointer, ctypes.POINTER(windows.AttributeTagInfo)).contents.FileAttributes = attributes
            return 1

        kernel.GetFileInformationByHandleEx.side_effect = information
        return kernel

    def test_exports_use_explicit_windows_abi_types(self):
        kernel = Mock()
        with patch.object(windows.ctypes, "WinDLL", return_value=kernel, create=True) as loader:
            self.assertIs(windows._kernel32(), kernel)
        loader.assert_called_once_with("kernel32", use_last_error=True)
        self.assertEqual(kernel.CreateFileW.restype, windows.HANDLE)
        self.assertEqual(len(kernel.CreateFileW.argtypes), 7)
        self.assertEqual(kernel.LockFileEx.argtypes,
                         [windows.HANDLE, windows.DWORD, windows.DWORD, windows.DWORD,
                          windows.DWORD, ctypes.POINTER(windows.Overlapped)])
        self.assertEqual(ctypes.sizeof(windows.AttributeTagInfo), 8)
        self.assertEqual(ctypes.sizeof(windows.Overlapped), 32 if ctypes.sizeof(windows.HANDLE) == 8 else 20)

    def test_synchronous_exclusive_full_range_and_close(self):
        kernel = self.kernel()
        with patch.object(windows, "_kernel32", return_value=kernel):
            with windows.locked("fixture.lock"):
                kernel.CloseHandle.assert_not_called()
        kernel.CreateFileW.assert_called_once_with(
            "fixture.lock", windows.GENERIC_READ_WRITE, windows.FILE_SHARE_READ_WRITE,
            None, windows.OPEN_ALWAYS, windows.FILE_FLAG_OPEN_REPARSE_POINT, None)
        handle, flags, reserved, low, high, pointer = kernel.LockFileEx.call_args.args
        self.assertEqual((handle, flags, reserved, low, high),
                         (123, windows.LOCKFILE_EXCLUSIVE_LOCK, 0, 0xFFFFFFFF, 0xFFFFFFFF))
        overlap = ctypes.cast(pointer, ctypes.POINTER(windows.Overlapped)).contents
        self.assertEqual((overlap.Offset, overlap.OffsetHigh, overlap.hEvent), (0, 0, None))
        kernel.CloseHandle.assert_called_once_with(123)

    def test_reparse_directory_and_device_never_lock(self):
        for attributes, kind in [(windows.FILE_ATTRIBUTE_REPARSE_POINT, 1),
                                 (windows.FILE_ATTRIBUTE_DIRECTORY, 1), (0, 2), (0, 3), (0, 0)]:
            with self.subTest(attributes=attributes, kind=kind):
                kernel = self.kernel(attributes, kind)
                with patch.object(windows, "_kernel32", return_value=kernel):
                    with self.assertRaisesRegex(ValueError, "regular lock file"):
                        with windows.locked("fixture.lock"):
                            self.fail("Invalid object acquired")
                kernel.LockFileEx.assert_not_called()
                kernel.CloseHandle.assert_called_once_with(123)

    def test_open_failure_never_closes_invalid_handle(self):
        kernel = self.kernel()
        kernel.CreateFileW.return_value = windows.INVALID_HANDLE_VALUE
        with patch.object(windows, "_kernel32", return_value=kernel), \
                patch.object(windows, "_last_error", return_value=OSError("open failed")):
            with self.assertRaisesRegex(OSError, "open failed"):
                with windows.locked("fixture.lock"):
                    self.fail("Open failure acquired")
        kernel.LockFileEx.assert_not_called()
        kernel.CloseHandle.assert_not_called()

    def test_metadata_and_lock_failures_close_without_entering(self):
        for name in ["GetFileInformationByHandleEx", "LockFileEx"]:
            with self.subTest(name=name):
                kernel = self.kernel()
                getattr(kernel, name).side_effect = None
                getattr(kernel, name).return_value = 0
                with patch.object(windows, "_kernel32", return_value=kernel), \
                        patch.object(windows, "_last_error", return_value=OSError(name)):
                    with self.assertRaisesRegex(OSError, name):
                        with windows.locked("fixture.lock"):
                            self.fail("Failed acquisition entered")
                kernel.CloseHandle.assert_called_once_with(123)

    def test_caller_exception_releases_handle(self):
        kernel = self.kernel()
        with patch.object(windows, "_kernel32", return_value=kernel):
            with self.assertRaisesRegex(RuntimeError, "caller"):
                with windows.locked("fixture.lock"):
                    raise RuntimeError("caller")
        kernel.CloseHandle.assert_called_once_with(123)

    def test_close_failure_is_not_certified(self):
        kernel = self.kernel()
        kernel.CloseHandle.return_value = 0
        with patch.object(windows, "_kernel32", return_value=kernel), \
                patch.object(windows, "_last_error", return_value=OSError("close")):
            with self.assertRaisesRegex(OSError, "close"):
                with windows.locked("fixture.lock"):
                    pass

    def test_dispatch_and_unsupported_platform_fail_closed(self):
        with patch.object(provenance.os, "name", "nt"), patch.object(windows, "locked") as lock:
            with provenance.locked("fixture.lock"):
                lock.return_value.__enter__.assert_called_once()
            lock.assert_called_once_with("fixture.lock")
            lock.return_value.__exit__.assert_called_once()
        with patch.object(provenance.os, "name", "unsupported"):
            with self.assertRaises(provenance.ProvenanceError):
                with provenance.locked("fixture.lock"):
                    self.fail("Unsupported platform entered")


class NativeHostLocks(unittest.TestCase):
    def test_real_process_waits_and_acquires_after_exception_release(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "ownership.lock"
            entered = Path(directory) / "entered"
            ready = Path(directory) / "ready"
            code = ("import sys;from pathlib import Path;from cargo_provenance import locked;"
                    "path=Path(sys.argv[1]);out=Path(sys.argv[2]);Path(sys.argv[3]).write_text('ready');"
                    "\nwith locked(path): out.write_text('acquired')")
            process = None
            try:
                with self.assertRaisesRegex(RuntimeError, "owner"):
                    with provenance.locked(path):
                        process = subprocess.Popen([sys.executable, "-c", code, str(path), str(entered), str(ready)],
                                                   cwd=Path(__file__).parent)
                        deadline = time.monotonic() + 10
                        while not ready.exists():
                            self.assertIsNone(process.poll())
                            self.assertLess(time.monotonic(), deadline)
                            time.sleep(.01)
                        with self.assertRaises(subprocess.TimeoutExpired):
                            process.wait(timeout=.5)
                        self.assertFalse(entered.exists())
                        raise RuntimeError("owner")
                self.assertEqual(process.wait(timeout=10), 0)
                self.assertEqual(entered.read_text(), "acquired")
            finally:
                if process and process.poll() is None:
                    process.terminate()
                    process.wait(timeout=10)


@unittest.skipUnless(os.name == "nt", "Requires native Windows; mocks do not verify Windows locks")
class NativeWindowsLocks(unittest.TestCase):
    def test_real_directory_and_symlink_are_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises((OSError, ValueError)):
                with provenance.locked(Path(directory)):
                    self.fail("Directory acquired")
            target = Path(directory) / "regular.lock"
            target.touch()
            link = Path(directory) / "linked.lock"
            try:
                link.symlink_to(target)
            except OSError as error:
                self.skipTest(f"Windows symlink privilege unavailable: {error}")
            with self.assertRaises((OSError, ValueError)):
                with provenance.locked(link):
                    self.fail("Symlink acquired")


if __name__ == "__main__":
    unittest.main()
