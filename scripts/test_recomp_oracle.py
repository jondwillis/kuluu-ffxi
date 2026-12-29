import json
import pathlib
import shutil
import struct
import tempfile
import unittest

import recomp_oracle as ro
import recomp_oracle_compare as compare

# A minimal stand-in for the reference runtime headers, and hand-written functions in the
# translation's file layout. None of this is translated code.
GUEST = r'''
#pragma once
#include <stdint.h>
#include <string.h>
extern unsigned char* rt_guest_base;
#define GUEST_PTR(a) (rt_guest_base + (uint32_t)(a))
static inline uint32_t rd32(uint32_t a) { uint32_t v; memcpy(&v, GUEST_PTR(a), 4); return v; }
static inline void wr32(uint32_t a, uint32_t v) { memcpy(GUEST_PTR(a), &v, 4); }
typedef struct Guest {
    uint32_t eax, ecx, edx, ebx, esp, ebp, esi, edi, fs_base;
    double st[8]; uint32_t top; uint16_t fcw;
} Guest;
typedef void (*GuestFn)(Guest*);
extern uint32_t rt_reloc_delta, rt_image_lo, rt_image_hi;
extern volatile uint32_t rt_lock_contended;
void rt_safepoint(void);
void rt_call_indirect(Guest* g, uint32_t target);
void rt_fatal(Guest* g, uint32_t addr, const char* what);
void rt_cpuid(Guest* g);
void rt_rdtsc(Guest* g);
void rt_host_thing(void);
'''
IMAGE_AT = 0x10010000
ARG = 'rd32(g->esp + 4)'
FUNCTIONS = {
    # add the table word at the image to twice the argument, through a callee
    '10001000': f'uint32_t a = {ARG}; g->esp -= 4; wr32(g->esp, a); g->esp -= 4; wr32(g->esp, 0); f_10001100(g);'
                f' g->esp += 4; g->eax += rd32({IMAGE_AT:#x}u); g->esp += 4;',
    '10001100': f'g->eax = {ARG} * 2; g->esp += 4;',
    '10001200': 'rt_call_indirect(g, 0x1234);',
    '10001300': 'g->eax = rd32(0x30000000u); g->esp += 4;',
    '10001400': f'wr32({IMAGE_AT:#x}u, 1); g->esp += 4;',
    '10001500': 'for (;;) rt_safepoint();',
    '10001600': 'g->st[g->top = 7] = 2.5; g->esp += 4;',
    '10001700': 'rt_host_thing(); g->esp += 4;',
    '10001800': f'g->eax = {ARG}; wr32({ro.SCRATCH:#x}u, g->eax + 1); g->esp += 4;',
    '10001900': 'g->esp -= 4; wr32(g->esp, 41); g->esp -= 4; wr32(g->esp, 0); f_10001100(g); g->esp += 4;'
                ' g->eax += 1; g->esp += 4;',
    '10001a00': 'g->eax = rd32(0x10900000u); g->esp += 4;',
}


def image(value):
    """A PE with one stored section: its header fields that the reader uses, and one word."""
    data = bytearray(0x400)
    struct.pack_into('<I', data, 0x3c, 0x40)
    struct.pack_into('<H', data, 0x46, 1)
    struct.pack_into('<H', data, 0x54, 0x20)
    struct.pack_into('<I', data, 0x74, 0x10000000)
    struct.pack_into('<III', data, 0x40 + 24 + 0x20 + 12, IMAGE_AT - 0x10000000, 4, 0x200)
    struct.pack_into('<I', data, 0x200, value)
    return bytes(data)


@unittest.skipUnless(shutil.which('cc'), 'no C compiler')
class Harness(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = pathlib.Path(tempfile.mkdtemp())
        cls.addClassCleanup(shutil.rmtree, cls.root, ignore_errors=True)
        tree = cls.root / 'generated'
        (tree / 'all').mkdir(parents=True)
        (cls.root / 'runtime').mkdir()
        (tree / 'build.json').write_text(json.dumps({'build': 'test'}))
        (cls.root / 'runtime/guest.h').write_text(GUEST)
        (tree / 'all/funcs.h').write_text(
            '#include "guest.h"\n' + ''.join(f'void f_{a}(Guest* g);\n' for a in FUNCTIONS))
        (tree / 'all/funcs_000.c').write_text(
            '#include "funcs.h"\n\n' + ''.join(f'void f_{a}(Guest* g)\n{{\n    {body}\n}}\n\n' for a, body in FUNCTIONS.items()))
        (cls.root / 'image.dll').write_bytes(image(1000))

    def oracle(self, *addresses, **options):
        return ro.Oracle(addresses, tree=self.root / 'generated', image=self.root / 'image.dll',
                         index_store=self.root / 'index.json', build_dir=self.root / 'build', **options)

    def test_a_call_compiles_its_callees_and_reads_the_image(self):
        oracle = self.oracle('10001000')
        self.assertEqual(oracle.call(args=[21]).eax, 1042)
        self.assertEqual(oracle.compiled, ['10001000', '10001100'])

    def test_memory_is_read_back_and_reset_between_calls(self):
        oracle = self.oracle('10001800')
        result = oracle.call(args=[6], read={ro.SCRATCH: 4})
        self.assertEqual(result.memory[ro.SCRATCH], (7).to_bytes(4, 'little'))
        oracle2 = self.oracle('10001300')
        self.assertEqual(oracle2.call(memory={0x30000000: (9).to_bytes(4, 'little')}).eax, 9)
        with self.assertRaisesRegex(ro.OracleError, 'unmapped'):
            oracle2.call()

    def test_memory_written_over_the_image_is_put_back(self):
        oracle = self.oracle('10001000')
        self.assertEqual(oracle.call(args=[0], memory={IMAGE_AT: (5).to_bytes(4, 'little')}).eax, 5)
        self.assertEqual(oracle.call(args=[0]).eax, 1000)

    def test_an_impure_function_stops_with_its_cause(self):
        for address, cause in (('10001200', 'indirect call or import'), ('10001300', 'unmapped.*30000000'),
                               ('10001400', 'read-only.*10010000'), ('10001500', 'loop budget'),
                               ('10001a00', 'unmapped.*10900000')):
            with self.subTest(address), self.assertRaisesRegex(ro.OracleError, cause):
                self.oracle(address, loops=100).call()
        with self.assertRaisesRegex(ro.OracleError, 'host services rt_host_thing'):
            self.oracle('10001700')

    def test_a_float_result_is_read_from_the_x87_stack(self):
        self.assertEqual(self.oracle('10001600').call().st0, 2.5)

    def test_a_stub_replaces_a_callee_and_records_its_arguments(self):
        oracle = self.oracle('10001900', stubs=[ro.Stub('f_10001100', 7, record=1)])
        result = oracle.call()
        self.assertEqual((result.eax, result.calls), (8, [{'stub': '10001100', 'args': [41]}]))
        self.assertEqual(oracle.call(returns={'10001100': 99}).eax, 100)
        self.assertEqual(oracle.record()['stubs'][0]['address'], '0x10001100')


class KuluuRestatement(unittest.TestCase):
    """The restatement reads its constants from the Rust source, and agrees with its Rust tests."""

    def test_timer_labels_of_the_status_ribbon(self):
        kuluu = compare.KuluuTimer()
        label = lambda left: kuluu.label((1000 + left) * 60, 1000)
        self.assertEqual([label(v) for v in (7, 60, 1799)], ['7', '1m', '29m'])
        self.assertEqual(label(kuluu.hide_below - 1), '')

    def test_moon_names_and_percent_of_the_clock_lines(self):
        kuluu = compare.KuluuClock()
        self.assertEqual(len(kuluu.phases), 8)
        full = (kuluu.cycle - kuluu.offset) * kuluu.per_day
        self.assertEqual((kuluu.fields(full)['moon_name'], kuluu.fields(full)['moon_percent']), ('Full Moon', 100))


if __name__ == '__main__':
    unittest.main()
