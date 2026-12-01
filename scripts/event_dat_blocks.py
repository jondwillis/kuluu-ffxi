#!/usr/bin/env python3
"""List the actor blocks and event ids of an FFXI event DAT.

Container layout (an interoperability contract, as parsed by ffxi-dat/src/event_dat.rs):
u32 BlockCount, u32 BlockSizes[BlockCount], then per block
u32 Actornumber, u32 TagCount, u16 TagOffset[TagCount], u16 EvectExecNum[TagCount], ...
Only the actor number and event ids are read; no bytecode is decoded or printed.

    python3 scripts/event_dat_blocks.py build/game-installs/30261102_0/ROM/21/40.DAT [actor-id ...]
"""
import struct
import sys


def blocks(data):
    count = struct.unpack_from('<I', data, 0)[0]
    sizes = struct.unpack_from(f'<{count}I', data, 4)
    pos = 4 + 4 * count
    for index, size in enumerate(sizes):
        actor, tags = struct.unpack_from('<II', data, pos)
        ids = struct.unpack_from(f'<{tags}H', data, pos + 8 + 2 * tags)
        yield index, actor, list(ids)
        pos += size


def main():
    data = open(sys.argv[1], 'rb').read()
    wanted = {int(a, 0) for a in sys.argv[2:]}
    for index, actor, ids in blocks(data):
        if not wanted or actor in wanted:
            print(f'block {index} actor {actor} ({actor:#010x}) events {ids}')


if __name__ == '__main__':
    main()
