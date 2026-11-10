"""Windows byte-range ownership for Cargo provenance and profile lock files.

API contracts: https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-lockfileex
"""

import contextlib
import ctypes
import os

DWORD = ctypes.c_uint32
HANDLE = ctypes.c_void_p
INVALID_HANDLE_VALUE = HANDLE(-1).value
GENERIC_READ_WRITE = 0xC0000000
FILE_SHARE_READ_WRITE = 0x00000003
OPEN_ALWAYS = 4
FILE_FLAG_OPEN_REPARSE_POINT = 0x00200000
FILE_ATTRIBUTE_DIRECTORY = 0x00000010
FILE_ATTRIBUTE_REPARSE_POINT = 0x00000400
FILE_TYPE_DISK = 1
FILE_ATTRIBUTE_TAG_INFO = 9
LOCKFILE_EXCLUSIVE_LOCK = 2
MAX_DWORD = 0xFFFFFFFF


class Overlapped(ctypes.Structure):
    _fields_ = [("Internal", ctypes.c_size_t), ("InternalHigh", ctypes.c_size_t),
                ("Offset", DWORD), ("OffsetHigh", DWORD), ("hEvent", HANDLE)]


class AttributeTagInfo(ctypes.Structure):
    _fields_ = [("FileAttributes", DWORD), ("ReparseTag", DWORD)]


def _kernel32():
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    signatures = {
        "CreateFileW": ([ctypes.c_wchar_p, DWORD, DWORD, HANDLE, DWORD, DWORD, HANDLE], HANDLE),
        "GetFileType": ([HANDLE], DWORD),
        "GetFileInformationByHandleEx": ([HANDLE, ctypes.c_int, HANDLE, DWORD], ctypes.c_int),
        "LockFileEx": ([HANDLE, DWORD, DWORD, DWORD, DWORD, ctypes.POINTER(Overlapped)], ctypes.c_int),
        "CloseHandle": ([HANDLE], ctypes.c_int),
    }
    for name, (arguments, result) in signatures.items():
        function = getattr(kernel, name)
        function.argtypes = arguments
        function.restype = result
    return kernel


def _last_error():
    return ctypes.WinError(ctypes.get_last_error())


@contextlib.contextmanager
def locked(path):
    kernel = _kernel32()
    # Cargo can open the same object; deletion must not replace its lock identity.
    handle = kernel.CreateFileW(os.fsdecode(path), GENERIC_READ_WRITE, FILE_SHARE_READ_WRITE,
                                None, OPEN_ALWAYS, FILE_FLAG_OPEN_REPARSE_POINT, None)
    if handle == INVALID_HANDLE_VALUE:
        raise _last_error()
    try:
        if kernel.GetFileType(handle) != FILE_TYPE_DISK:
            raise ValueError(f"Not a regular lock file: {path}")
        attributes = AttributeTagInfo()
        if not kernel.GetFileInformationByHandleEx(handle, FILE_ATTRIBUTE_TAG_INFO,
                                                  ctypes.byref(attributes), ctypes.sizeof(attributes)):
            raise _last_error()
        if attributes.FileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY):
            raise ValueError(f"Not a regular lock file: {path}")
        # A synchronous handle and no FAIL_IMMEDIATELY preserve POSIX blocking ownership.
        overlapped = Overlapped()
        if not kernel.LockFileEx(handle, LOCKFILE_EXCLUSIVE_LOCK, 0,
                                 MAX_DWORD, MAX_DWORD, ctypes.byref(overlapped)):
            raise _last_error()
        yield
    finally:
        # CloseHandle releases the byte-range lock, including exceptional exits.
        if not kernel.CloseHandle(handle):
            raise _last_error()
