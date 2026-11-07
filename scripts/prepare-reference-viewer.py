#!/usr/bin/env python3
"""Prepare a fresh private October game/viewer namespace without launching anything.

This host-only helper leaves source installations unchanged. It does not isolate launcher
settings, registry, cache, HOME, or runtime output. Use an isolated launcher for those paths.
USER, SYS, Tools, ToolsEU, and ToolsUS are copied without following symlinks. TEMP starts empty.
Only ROM/ROM2..9, sound/sound2..9, and mov directories may remain immutable source links.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat

GAME_VERSION = '30261006_0'
EXPECTED_DLLS = {
    'FFXiMain.dll': '042884888eea4fadac183e520f2ae9f8c4fa267860e685048e1880efd358e872',
    'FFXi.dll': '760f8245173c85976ddf2b0828f90a11db6a2987e96982efc58df812dff5b2a4',
}
DICTIONARY_SHA256 = 'c807401866087a60ec5a1bb2d70b0a2964a605ad9fb031c5ddd716ec95d3edf5'
DICTIONARY_SIZE = 626608
PRIVATE_DIRECTORIES = {'USER', 'SYS', 'Tools', 'ToolsEU', 'ToolsUS'}
IMMUTABLE_DIRECTORY = re.compile(r'(?:ROM(?:[2-9])?|sound(?:[2-9])?|mov)\Z')
DIRECTORY_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW


def digest(data):
    return hashlib.sha256(data).hexdigest()


def read_regular(directory_fd, name):
    fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=directory_fd)
    with os.fdopen(fd, 'rb') as stream:
        metadata = os.fstat(stream.fileno())
        if not stat.S_ISREG(metadata.st_mode):
            raise ValueError(f'Expected a regular source file: {name}')
        return stream.read(), metadata


def read_dictionary(viewer):
    fd = os.open(viewer, DIRECTORY_FLAGS)
    try:
        for component in ('data', 'dic'):
            child = os.open(component, DIRECTORY_FLAGS, dir_fd=fd)
            os.close(fd)
            fd = child
        data, _ = read_regular(fd, 'entryz.dic')
    finally:
        os.close(fd)
    if len(data) != DICTIONARY_SIZE or digest(data) != DICTIONARY_SHA256:
        raise ValueError('Viewer dictionary does not match the qualified resource')
    return data


def copy_file(directory_fd, name, destination, relative, records):
    data, metadata = read_regular(directory_fd, name)
    with destination.open('xb') as stream:
        stream.write(data)
    destination.chmod(stat.S_IMODE(metadata.st_mode))
    os.utime(destination, ns=(metadata.st_atime_ns, metadata.st_mtime_ns))
    records.append({'path': str(relative), 'bytes': len(data), 'sha256': digest(data)})


def validate_private_tree(source_fd, relative):
    for name in os.listdir(source_fd):
        metadata = os.stat(name, dir_fd=source_fd, follow_symlinks=False)
        if stat.S_ISDIR(metadata.st_mode):
            child = os.open(name, DIRECTORY_FLAGS, dir_fd=source_fd)
            try:
                validate_private_tree(child, relative / name)
            finally:
                os.close(child)
        elif not stat.S_ISREG(metadata.st_mode):
            raise ValueError(f'Unsupported private source entry: {relative / name}')


def copy_directory(source_fd, destination, relative, records):
    destination.mkdir(mode=0o700)
    for name in sorted(os.listdir(source_fd)):
        metadata = os.stat(name, dir_fd=source_fd, follow_symlinks=False)
        target = destination / name
        if stat.S_ISDIR(metadata.st_mode):
            child = os.open(name, DIRECTORY_FLAGS, dir_fd=source_fd)
            try:
                copy_directory(child, target, relative / name, records)
            finally:
                os.close(child)
        elif stat.S_ISREG(metadata.st_mode):
            copy_file(source_fd, name, target, relative / name, records)
        else:
            raise ValueError(f'Unsupported private source entry: {relative / name}')


def prepare(game, viewer, output):
    game = Path(game).resolve(strict=True)
    viewer = Path(viewer).resolve(strict=True)
    requested = Path(output).absolute()
    parent = requested.parent.resolve(strict=True)
    output = parent / requested.name
    if output.exists() or output.is_symlink():
        raise ValueError('Output must not exist, including as a symlink')
    for source in (game, viewer):
        if output.is_relative_to(source) or source.is_relative_to(output):
            raise ValueError('Output must not overlap either source installation')
    dictionary = read_dictionary(viewer)
    source_fd = os.open(game, DIRECTORY_FLAGS)
    owned_identity = None
    try:
        for name, expected in EXPECTED_DLLS.items():
            data, _ = read_regular(source_fd, name)
            if digest(data) != expected:
                raise ValueError(f'Game DLL does not match October: {name}')
        entries = []
        for name in sorted(os.listdir(source_fd)):
            metadata = os.stat(name, dir_fd=source_fd, follow_symlinks=False)
            if stat.S_ISDIR(metadata.st_mode):
                if name not in PRIVATE_DIRECTORIES | {'TEMP'} and not IMMUTABLE_DIRECTORY.fullmatch(name):
                    raise ValueError(f'Unexpected source directory: {name}')
            elif not stat.S_ISREG(metadata.st_mode):
                raise ValueError(f'Unsupported source entry: {name}')
            if stat.S_ISDIR(metadata.st_mode) and name in PRIVATE_DIRECTORIES | {'TEMP'}:
                child = os.open(name, DIRECTORY_FLAGS, dir_fd=source_fd)
                try:
                    validate_private_tree(child, Path(name))
                finally:
                    os.close(child)
            entries.append((name, metadata))
        output.mkdir(mode=0o700)
        metadata = output.stat()
        owned_identity = (metadata.st_dev, metadata.st_ino)
        game_output = output / 'game'
        game_output.mkdir(mode=0o700)
        records, links = [], []
        for name, metadata in entries:
            target = game_output / name
            if stat.S_ISREG(metadata.st_mode):
                copy_file(source_fd, name, target, Path('game') / name, records)
            elif name == 'TEMP':
                target.mkdir(mode=0o700)
            elif name in PRIVATE_DIRECTORIES:
                child = os.open(name, DIRECTORY_FLAGS, dir_fd=source_fd)
                try:
                    copy_directory(child, target, Path('game') / name, records)
                finally:
                    os.close(child)
            else:
                target.symlink_to(game / name, target_is_directory=True)
                links.append({'path': str(Path('game') / name), 'source': str(game / name)})
        for name in ('USER', 'SYS', 'TEMP'):
            (game_output / name).mkdir(mode=0o700, exist_ok=True)
        for name, expected in EXPECTED_DLLS.items():
            if digest((game_output / name).read_bytes()) != expected:
                raise ValueError(f'Copied game DLL changed: {name}')
        dictionary_output = output / 'PlayOnlineViewer/data/dic/entryz.dic'
        dictionary_output.parent.mkdir(parents=True, mode=0o700)
        with dictionary_output.open('xb') as stream:
            stream.write(dictionary)
        dictionary_output.chmod(0o444)
        if digest(dictionary_output.read_bytes()) != DICTIONARY_SHA256:
            raise ValueError('Copied dictionary verification failed')
        manifest = {
            'schema_version': 1, 'game_version': GAME_VERSION,
            'source_game': str(game), 'source_viewer': str(viewer),
            'game': str(game_output), 'dll_sha256': dict(EXPECTED_DLLS),
            'dictionary': {'path': 'PlayOnlineViewer/data/dic/entryz.dic',
                           'bytes': DICTIONARY_SIZE, 'sha256': DICTIONARY_SHA256},
            'private_files': records, 'immutable_links': links,
            'runtime_isolation': False,
        }
        with (output / 'manifest.json').open('x') as stream:
            json.dump(manifest, stream, indent=2)
            stream.write('\n')
        return {'game': str(game_output), 'manifest': str(output / 'manifest.json'),
                'game_version': GAME_VERSION, 'dictionary_sha256': DICTIONARY_SHA256,
                'runtime_isolation': False}
    except BaseException:
        if owned_identity is not None:
            metadata = output.lstat()
            if stat.S_ISDIR(metadata.st_mode) and (metadata.st_dev, metadata.st_ino) == owned_identity:
                shutil.rmtree(output)
            else:
                raise RuntimeError('Output ownership changed; cleanup refused')
        raise
    finally:
        os.close(source_fd)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--game', required=True, type=Path)
    parser.add_argument('--viewer', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    arguments = parser.parse_args()
    try:
        result = prepare(arguments.game, arguments.viewer, arguments.output)
    except (OSError, ValueError, RuntimeError) as error:
        parser.exit(1, f'{error}\n')
    print(json.dumps(result))


if __name__ == '__main__':
    main()
