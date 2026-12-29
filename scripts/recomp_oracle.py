#!/usr/bin/env python3
"""Call one translated function of the baseline reference as an input/output oracle.

The function and the functions it calls are compiled with the host C compiler into a shared
library under build/recomp-oracle/, which Git ignores. It runs on a 4 GB guest window that holds
only the stored sections of the baseline FFXiMain image (read-only), a stack and a scratch buffer.
A call that leaves this model stops with an error: an indirect call or import, a touch of
unmapped memory, a write to the image, or a loop past the budget. Zero-filled globals are unmapped,
except those that share the last host page of a stored section, which read as zero. A stub replaces a callee that is not pure; each stub is recorded with the table.

The table is evidence for that build only. It holds inputs and outputs, never translated code.

    recomp_oracle.py 10103c60 --args 3600
    recomp_oracle.py 10103cf0 --args 0 --args 3456 --out artifacts/x/table.json
    recomp_oracle.py 10228710 --reg ecx=0x20000000 --memory 0x20000000=04000020 --memory 0x20000004=00000007
"""
import argparse
import ctypes
import dataclasses
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys

import build_storage
import reference_function

STACK = 0x00100000
STACK_SIZE = 0x00100000
SCRATCH = 0x20000000
SCRATCH_SIZE = 0x10000
# The x87 precision field. The game thread runs Direct3D 8, which selects 24 bits.
PRECISION = {24: 0x007F, 53: 0x027F, 64: 0x037F}
MOST_FUNCTIONS = 64
MOST_STUB_ARGS = 8
MOST_STUB_CALLS = 64
CALLEE = re.compile(r'\bf_([0-9a-f]{8})(?:_body)?\(g\)')
ROOT = pathlib.Path(__file__).resolve().parents[1]

DRIVER = r'''
#include "funcs.h"
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

unsigned char* rt_guest_base;
uint32_t rt_reloc_delta, rt_image_lo, rt_image_hi;
volatile uint32_t rt_lock_contended = 1; /* every backward jump reaches rt_safepoint */

static sigjmp_buf stop;
static char reason[200];
static long budget;
static uint32_t returns[MOST_STUBS];
static uint32_t logged[MOST_CALLS][2 + MOST_ARGS];
static int log_count;

#define WINDOW ((size_t)1 << 32)
#define STOP(...) do { snprintf(reason, sizeof reason, __VA_ARGS__); siglongjmp(stop, 1); } while (0)

void rt_safepoint(void) { if (--budget < 0) STOP("not finished: more than the loop budget of backward jumps"); }
void rt_call_indirect(Guest* g, uint32_t target) { (void)g; STOP("not pure: indirect call or import, target %08x", target); }
void rt_fatal(Guest* g, uint32_t addr, const char* what) { (void)g; STOP("stopped at %08x: %s", addr, what); }
void rt_cpuid(Guest* g) { (void)g; STOP("not pure: cpuid"); }
void rt_rdtsc(Guest* g) { (void)g; STOP("not pure: reads the time stamp counter"); }

static void oracle_stub(Guest* g, int index, int record, int pop)
{
    if (log_count >= MOST_CALLS) STOP("not finished: more stub calls than the log holds");
    uint32_t* row = logged[log_count++];
    row[0] = (uint32_t)index;
    row[1] = (uint32_t)record;
    for (int k = 0; k < record; ++k) row[2 + k] = rd32(g->esp + 4 + 4 * (uint32_t)k);
    g->eax = returns[index];
    g->esp += 4 + (uint32_t)pop;
}

STUBS

static const GuestFn entries[] = { ENTRIES };

static void on_fault(int sig, siginfo_t* info, void* context)
{
    (void)context;
    unsigned char* at = (unsigned char*)info->si_addr;
    if (at >= rt_guest_base && at < rt_guest_base + WINDOW)
        STOP("not pure: touches unmapped or read-only guest memory at %08x", (uint32_t)(at - rt_guest_base));
    signal(sig, SIG_DFL);
}

static size_t page(void) { return (size_t)sysconf(_SC_PAGESIZE); }

static int protect(uint32_t addr, uint32_t len, int prot)
{
    size_t start = addr & ~(page() - 1);
    size_t end = ((size_t)addr + len + page() - 1) & ~(page() - 1);
    return mprotect(rt_guest_base + start, end - start, prot);
}

int oracle_init(void)
{
    void* window = mmap(0, WINDOW + 0x10000, PROT_NONE, MAP_PRIVATE | MAP_ANON, -1, 0);
    if (window == MAP_FAILED) return -1;
    rt_guest_base = window;
    return protect(STACK_BASE, STACK_BYTES, PROT_READ | PROT_WRITE)
        | protect(SCRATCH_BASE, SCRATCH_BYTES, PROT_READ | PROT_WRITE);
}

int oracle_map(uint32_t addr, const void* data, uint32_t len)
{
    if (protect(addr, len, PROT_READ | PROT_WRITE)) return -1;
    memcpy(GUEST_PTR(addr), data, len);
    return protect(addr, len, PROT_READ);
}

/* Explicit state for one call. Outside the stack and scratch buffer the pages are made
 * writable, and oracle_restore puts back what they held. */
#define MOST_PAGES 64
static struct { uint32_t addr; int mapped; unsigned char old[65536]; } saved[MOST_PAGES];
static int saved_count;

static int own_memory(uint32_t a, uint32_t len)
{
    return (a >= STACK_BASE && (size_t)a + len <= (size_t)STACK_BASE + STACK_BYTES)
        || (a >= SCRATCH_BASE && (size_t)a + len <= (size_t)SCRATCH_BASE + SCRATCH_BYTES);
}

static int probe(uint32_t a)
{
    struct sigaction action, old_segv, old_bus;
    memset(&action, 0, sizeof action);
    action.sa_sigaction = on_fault;
    action.sa_flags = SA_SIGINFO;
    sigaction(SIGSEGV, &action, &old_segv);
    sigaction(SIGBUS, &action, &old_bus);
    volatile int mapped = 0;
    if (!sigsetjmp(stop, 1)) { (void)*(volatile unsigned char*)GUEST_PTR(a); mapped = 1; }
    sigaction(SIGSEGV, &old_segv, 0);
    sigaction(SIGBUS, &old_bus, 0);
    return mapped;
}

int oracle_poke(uint32_t a, const void* data, uint32_t len)
{
    if (!own_memory(a, len))
    {
        uint32_t size = (uint32_t)page();
        for (uint64_t at = a & ~(size - 1); at < (uint64_t)a + len; at += size)
        {
            if (saved_count >= MOST_PAGES || size > sizeof saved[0].old) return -1;
            saved[saved_count].addr = (uint32_t)at;
            saved[saved_count].mapped = probe((uint32_t)at);
            if (saved[saved_count].mapped) memcpy(saved[saved_count].old, GUEST_PTR(at), size);
            if (protect((uint32_t)at, size, PROT_READ | PROT_WRITE)) return -1;
            ++saved_count;
        }
    }
    memcpy(GUEST_PTR(a), data, len);
    return 0;
}

void oracle_restore(void)
{
    uint32_t size = (uint32_t)page();
    while (saved_count)
    {
        --saved_count;
        uint32_t at = saved[saved_count].addr;
        protect(at, size, PROT_READ | PROT_WRITE);
        if (saved[saved_count].mapped) { memcpy(GUEST_PTR(at), saved[saved_count].old, size); protect(at, size, PROT_READ); }
        else { memset(GUEST_PTR(at), 0, size); protect(at, size, PROT_NONE); }
    }
}

void oracle_reset(void)
{
    memset(GUEST_PTR(STACK_BASE), 0, STACK_BYTES);
    memset(GUEST_PTR(SCRATCH_BASE), 0, SCRATCH_BYTES);
}

int oracle_peek(uint32_t a, void* out, uint32_t len)
{
    for (uint32_t k = 0; k < len; ++k)
    {
        if (!own_memory(a + k, 1) && !probe(a + k)) return -1;
        ((unsigned char*)out)[k] = *GUEST_PTR(a + k);
    }
    return 0;
}

/* regs: eax ecx edx ebx ebp esi edi on entry; eax edx on return. */
int oracle_call(int entry, const uint32_t* regs, const uint32_t* args, int count, uint32_t fcw,
                const uint32_t* stub_returns, long loops, uint32_t* out, double* st0)
{
    static Guest guest;
    memset(&guest, 0, sizeof guest);
    guest.eax = regs[0]; guest.ecx = regs[1]; guest.edx = regs[2]; guest.ebx = regs[3];
    guest.ebp = regs[4]; guest.esi = regs[5]; guest.edi = regs[6];
    guest.fcw = (uint16_t)fcw;
    /* fs:[0] ends the SEH chain that a function with a handler links into. */
    guest.fs_base = SCRATCH_BASE + SCRATCH_BYTES - 0x1000;
    wr32(guest.fs_base, 0xFFFFFFFFu);
    uint32_t esp = STACK_BASE + STACK_BYTES - 0x1000;
    for (int k = count - 1; k >= 0; --k) { esp -= 4; wr32(esp, args[k]); }
    esp -= 4; wr32(esp, 0);
    guest.esp = esp;
    memcpy(returns, stub_returns, sizeof returns);
    log_count = 0;
    budget = loops;
    reason[0] = 0;

    struct sigaction action, old_segv, old_bus;
    memset(&action, 0, sizeof action);
    action.sa_sigaction = on_fault;
    action.sa_flags = SA_SIGINFO;
    sigaction(SIGSEGV, &action, &old_segv);
    sigaction(SIGBUS, &action, &old_bus);
    int failed = 0;
    if (sigsetjmp(stop, 1)) failed = 1;
    else entries[entry](&guest);
    sigaction(SIGSEGV, &old_segv, 0);
    sigaction(SIGBUS, &old_bus, 0);
    out[0] = guest.eax; out[1] = guest.edx; out[2] = (guest.top & 7u) != 0;
    *st0 = guest.st[guest.top & 7u];
    return failed;
}

const char* oracle_reason(void) { return reason; }
int oracle_log(uint32_t* out) { memcpy(out, logged, sizeof logged); return log_count; }
'''


class OracleError(Exception):
    """The function cannot run, or a call left the oracle's model."""


@dataclasses.dataclass(frozen=True)
class Stub:
    """A callee replaced by a fixed return value; `record` stack arguments are logged."""
    address: str
    value: int = 0
    pop: int = 0
    record: int = 0


@dataclasses.dataclass
class Result:
    eax: int
    edx: int
    st0: float | None
    memory: dict
    calls: list


def plain(address):
    """Return the 8-digit form of an address written with or without f_ or 0x."""
    return re.sub(r'^(f_|0x)', '', str(address).lower()).zfill(8)


def closure(entries, stubs, body_of):
    """Return {address: body} for the entries and every function they call directly."""
    bodies, wanted = {}, [a for a in entries if a not in stubs]
    while wanted:
        address = wanted.pop()
        if address in bodies:
            continue
        bodies[address] = body_of(address)
        if len(bodies) > MOST_FUNCTIONS:
            raise OracleError(f'not a small pure function: it calls more than {MOST_FUNCTIONS} functions;'
                              ' stub the ones that are not part of the computation')
        wanted.extend(c for c in CALLEE.findall(bodies[address]) if c != address and c not in stubs)
    return bodies


def source(entries, stubs, bodies):
    """Return the one C file of the library."""
    header = (f'#define MOST_STUBS {max(1, len(stubs))}\n#define MOST_CALLS {MOST_STUB_CALLS}\n'
              f'#define MOST_ARGS {MOST_STUB_ARGS}\n#define STACK_BASE {STACK:#x}u\n#define STACK_BYTES {STACK_SIZE:#x}u\n'
              f'#define SCRATCH_BASE {SCRATCH:#x}u\n#define SCRATCH_BYTES {SCRATCH_SIZE:#x}u\n')
    fakes = '\n'.join(f'void f_{s.address}(Guest* g) {{ oracle_stub(g, {index}, {s.record}, {s.pop}); }}'
                      for index, s in enumerate(stubs.values()))
    driver = DRIVER.replace('STUBS\n\nstatic', fakes + '\n\nstatic').replace(
        'ENTRIES', ', '.join(f'f_{a}' for a in entries))
    renamed = (re.sub(r'^void (f_[0-9a-f]{8})_body\(', r'void \1(', body, flags=re.M) for body in bodies.values())
    return header + driver + '\n' + '\n\n'.join(renamed) + '\n'


class Oracle:
    """Functions of one baseline translation, compiled and callable.

    `tree`, `runtime`, `image` and `index_store` default to the baseline tree of the main checkout.
    """

    def __init__(self, addresses, stubs=(), precision=24, tree=None, runtime=None, image=None,
                 index_store=None, build_dir=None, loops=1_000_000):
        primary = pathlib.Path(build_storage.PRIMARY)
        if tree is None:
            tree, self.build = reference_function.baseline_tree(primary)
        else:
            tree = pathlib.Path(tree)
            self.build = json.loads((tree / 'build.json').read_text())['build']
        self.tree = tree
        self.runtime = pathlib.Path(runtime or tree.parent / 'runtime')
        self.image = pathlib.Path(image or tree / 'images' / self.build / 'FFXiMain.unpacked.dll')
        self.entries = [plain(a) for a in addresses]
        self.stubs = {plain(s.address): dataclasses.replace(s, address=plain(s.address)) for s in stubs}
        if any(s.record > MOST_STUB_ARGS for s in self.stubs.values()):
            raise OracleError(f'a stub records at most {MOST_STUB_ARGS} arguments')
        self.precision, self.loops = precision, loops
        index = reference_function.function_index(tree, pathlib.Path(index_store or primary / 'build/reference-function-index.json'))

        def body_of(address):
            places = index.get(f'f_{address}')
            if not places:
                raise OracleError(f'f_{address} is not a translated function of {tree}')
            return max(reference_function.bodies(tree, places), key=lambda b: len(reference_function.listing(b)))

        bodies = closure(self.entries, self.stubs, body_of)
        self.compiled = sorted(bodies)
        self.library = self._compile(source(self.entries, self.stubs, bodies), pathlib.Path(build_dir or ROOT / 'build/recomp-oracle'))
        self._map_image()

    def _compile(self, text, build_dir):
        compiler = os.environ.get('CC') or shutil.which('cc')
        if not compiler:
            raise OracleError('no C compiler found; set CC')
        digest = hashlib.sha256((text + (self.runtime / 'guest.h').read_text(encoding='latin-1')).encode('latin-1', 'replace')).hexdigest()[:16]
        folder = build_dir / digest
        folder.mkdir(parents=True, exist_ok=True)
        code, library = folder / 'oracle.c', folder / f'oracle-{os.getpid()}-{id(self):x}.dylib'
        code.write_text(text, encoding='latin-1')
        # -ffp-contract=off: a fused multiply-add would round differently from the x87.
        command = [compiler, '-std=gnu11', '-O1', '-fPIC', '-shared', '-w', '-ffp-contract=off', '-fno-strict-aliasing',
                   '-DRT_GUEST_WINDOW', f'-I{self.tree / "all"}', f'-I{self.runtime}', str(code), '-o', str(library), '-lm']
        done = subprocess.run(command, capture_output=True, text=True, preexec_fn=lambda: os.nice(10))
        if done.returncode:
            missing = sorted(set(re.findall(r'"_?(rt_\w+|f_\w+)"', done.stderr)))
            if missing:
                raise OracleError('not pure: it uses host services ' + ', '.join(missing))
            raise OracleError('the C compiler failed:\n' + done.stderr[-2000:])
        loaded = ctypes.CDLL(str(library))
        library.unlink()
        loaded.oracle_reason.restype = ctypes.c_char_p
        return loaded

    def _map_image(self):
        if self.library.oracle_init():
            raise OracleError('cannot reserve the guest window')
        if not self.image.exists():
            raise OracleError(f'no image at {self.image}')
        data = self.image.read_bytes()
        for start, size, at in reference_function.sections(data):
            stored = data[at:at + size]
            if stored and self.library.oracle_map(ctypes.c_uint32(start), stored, len(stored)):
                raise OracleError(f'cannot map the image section at {start:#x}')

    def text(self, address):
        """Return the NUL-terminated string that the image stores at a loaded address."""
        out = bytearray()
        while len(out) < 256:
            byte = self.peek(address + len(out), 1)
            if byte == b'\0':
                break
            out += byte
        return out.decode('cp932', 'replace')

    def peek(self, address, length):
        out = ctypes.create_string_buffer(length)
        if self.library.oracle_peek(ctypes.c_uint32(address), out, length):
            raise OracleError(f'{address:#x} is not mapped guest memory')
        return out.raw

    def call(self, address=None, args=(), regs=None, memory=None, read=None, returns=None):
        """Call an entry on clean stack and scratch memory.

        `memory` is {address: bytes} written before the call, `read` is {address: length} read
        after it, and `returns` replaces the return value of a stub for this call.
        """
        address = plain(address or self.entries[0])
        if address not in self.entries:
            raise OracleError(f'f_{address} is not an entry of this oracle')
        names = ('eax', 'ecx', 'edx', 'ebx', 'ebp', 'esi', 'edi')
        regs = regs or {}
        if set(regs) - set(names):
            raise OracleError(f'unknown register: {sorted(set(regs) - set(names))}')
        values = {plain(k): v for k, v in (returns or {}).items()}
        if set(values) - set(self.stubs):
            raise OracleError(f'a return value for a function that is not stubbed: {sorted(set(values) - set(self.stubs))}')
        stubbed = [values.get(a, s.value) & 0xFFFFFFFF for a, s in self.stubs.items()] or [0]
        library = self.library
        library.oracle_restore()
        library.oracle_reset()
        for at, data in (memory or {}).items():
            if library.oracle_poke(ctypes.c_uint32(at), bytes(data), len(data)):
                raise OracleError(f'cannot write guest memory at {at:#x}')
        words = lambda items: (ctypes.c_uint32 * max(1, len(items)))(*(item & 0xFFFFFFFF for item in items))
        out, st0 = (ctypes.c_uint32 * 3)(), ctypes.c_double()
        failed = library.oracle_call(self.entries.index(address), words([regs.get(n, 0) for n in names]), words(list(args)),
                                     len(args), PRECISION[self.precision], words(stubbed),
                                     ctypes.c_long(self.loops), out, ctypes.byref(st0))
        if failed:
            raise OracleError(f'f_{address}: ' + library.oracle_reason().decode())
        log = (ctypes.c_uint32 * (MOST_STUB_CALLS * (2 + MOST_STUB_ARGS)))()
        keys = list(self.stubs)
        calls = []
        for row in range(library.oracle_log(log)):
            at = row * (2 + MOST_STUB_ARGS)
            calls.append({'stub': keys[log[at]], 'args': list(log[at + 2:at + 2 + log[at + 1]])})
        return Result(out[0], out[1], st0.value if out[2] else None,
                      {at: self.peek(at, length) for at, length in (read or {}).items()}, calls)

    def record(self):
        """Return the identity of what ran, for the head of a table."""
        baseline = self.tree.parent
        pin = subprocess.run(['git', '-C', str(baseline), 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
        return {'oracle': 'scripts/recomp_oracle.py', 'game': 'FFXiMain', 'game_build': self.build,
                'reference_pin': pin or None, 'functions': ['0x' + a for a in self.entries],
                'compiled_functions': ['0x' + a for a in self.compiled],
                'stubs': [{'address': '0x' + s.address, 'returns': s.value, 'pops': s.pop, 'records': s.record}
                          for s in self.stubs.values()],
                'x87_precision_bits': self.precision}


def number(text):
    return int(text, 0) & 0xFFFFFFFF


def pair(text):
    key, _, value = text.partition('=')
    return key, value


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('address')
    parser.add_argument('--args', action='append', default=[], help='stack arguments of one row, comma separated')
    parser.add_argument('--reg', action='append', default=[], type=pair, help='register=value, for every row')
    parser.add_argument('--memory', action='append', default=[], type=pair, help='address=hexbytes, for every row')
    parser.add_argument('--read', action='append', default=[], help='address:length read after each row')
    parser.add_argument('--stub', action='append', default=[], help='address[=return[:popped bytes[:recorded args]]]')
    parser.add_argument('--precision', type=int, choices=sorted(PRECISION), default=24)
    parser.add_argument('--out', type=pathlib.Path, help='write the table here as JSON')
    args = parser.parse_args(argv)
    try:
        stubs = []
        for text in args.stub:
            address, value = pair(text)
            parts = [int(p, 0) for p in value.split(':') if p] + [0, 0, 0]
            stubs.append(Stub(address, *parts[:3]))
        oracle = Oracle([args.address], stubs, args.precision)
        regs = {k: number(v) for k, v in args.reg}
        memory = {number(k): bytes.fromhex(v) for k, v in args.memory}
        read = {number(a): int(n, 0) for a, n in (t.split(':') for t in args.read)}
        rows = []
        for group in args.args or ['']:
            values = [number(v) for v in group.split(',') if v]
            result = oracle.call(args=values, regs=regs, memory=memory, read=read)
            row = {'args': values, 'eax': result.eax, 'edx': result.edx}
            if result.st0 is not None:
                row['st0'] = result.st0
            if read:
                row['memory'] = {f'{a:#x}': b.hex() for a, b in result.memory.items()}
            if result.calls:
                row['stub_calls'] = result.calls
            rows.append(row)
    except OracleError as error:
        print(f'recomp_oracle: {error}', file=sys.stderr)
        return 1
    table = json.dumps(oracle.record() | {'registers': regs, 'memory': {f'{a:#x}': b.hex() for a, b in memory.items()},
                                          'rows': rows}, indent=1)
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(table + '\n')
    else:
        print(table)
    return 0


if __name__ == '__main__':
    sys.exit(main())
