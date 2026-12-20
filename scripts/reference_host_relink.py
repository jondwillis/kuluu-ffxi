#!/usr/bin/env python3
"""Relink the host of a reference clone after a change to runtime or host sources only.

`tools/build_posix.py app` runs the translator first, which needs the clone's venv
(capstone). A clone on the shared SMB volume has a venv without its python links, so
that route fails. This script imports the clone's build tool, compiles the stale
objects, links `build/host64`, copies it into the existing app bundle and signs the
bundle ad hoc. It never runs the translator.

Usage: python3 scripts/reference_host_relink.py /Volumes/Kuluu/src/xi-ref-fog

Lease `build:<clone>` first, and stop every client of that clone: the copy replaces
the running executable.
"""
import argparse
import os
import shutil
import subprocess
import sys


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('clone', help='reference clone with an earlier app build')
    root = os.path.abspath(ap.parse_args().clone)
    sys.path.insert(0, os.path.join(root, 'tools'))
    os.chdir(root)
    import build_posix as b  # noqa: E402  (the clone's own build tool)

    sdl_cflags, sdl_libs = b.sdl()
    tls_cflags, tls_libs = b.tls()
    objs = b.compile_stale(b.generated('all'), 'build/all64', ['-I', 'generated/all'])
    objs += b.compile_stale(b.generated('ffxi'), 'build/ffxi64', ['-I', 'generated/ffxi'])
    addon_cflags, addon_libs = b.addons()
    objs += b.compile_stale(b.PORTABLE + b.HOST_SOURCES + b.ADDON_SOURCES, 'build/obj/host64',
                            sdl_cflags + tls_cflags + addon_cflags)
    export = ['-Wl,-export_dynamic'] if sys.platform == 'darwin' else ['-rdynamic']
    b.run(b.CC + b.PIE_LINK + ['-o', 'build/host64'] + objs + sdl_libs + tls_libs + addon_libs + b.GFX_LIBS
          + ['-lm', '-lpthread'] + export)
    bundle = os.path.join(root, 'build', b.APP_NAME + '.app')
    shutil.copy(os.path.join(root, 'build', 'host64'), os.path.join(bundle, 'Contents', 'MacOS', b.APP_NAME))
    subprocess.check_call(['codesign', '--force', '-s', '-', bundle])
    print('relinked', bundle)


if __name__ == '__main__':
    main()
