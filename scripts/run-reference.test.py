"""Offline checks for reference profile isolation; no game or account access."""
import os
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch
import json

REFERENCE = runpy.run_path(str(Path(__file__).with_name('run-reference.py')))


class ReferenceProfileTests(unittest.TestCase):
    def test_default_launcher_forwards_baseline_without_exposing_password(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            data = Path(temp)
            credentials = data / 'private.json'
            credentials.write_text(json.dumps({'user': 'Test', 'password': 'synthetic-secret'}))
            credentials.chmod(0o600)
            main = REFERENCE['main']
            with patch.dict(main.__globals__, {'DATA': data, 'REF': data / 'reference'}), \
                    patch('sys.argv', ['run-reference.py', '--credentials', str(credentials),
                                       '--game', str(data / 'game')]), \
                    patch('os.chdir'), patch('os.execv') as execute:
                main()
            arguments = execute.call_args.args[1]
            pairs = dict(zip(arguments[1::2], arguments[2::2]))
            self.assertEqual(pairs['--data-dir'], str(data / 'baseline-runtime'))
            self.assertEqual(pairs['--lod'], 'game')
            self.assertEqual(os.environ['FFXI_FX'], '0')
            self.assertNotIn('synthetic-secret', arguments)
            self.assertEqual(os.environ['FFXI_PASSWORD'], 'synthetic-secret')

    def test_baseline_ignores_inherited_effects_and_saved_enhancements(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
            'FFXI_FX': '1', 'FFXI_FX_RT': '1', 'FFXI_FX_FILE': '/unrelated/fx.txt',
            'FFXI_FX_SCENE': '2', 'FFXI_BUNDLED_TEXTURES': '1', 'FFXI_PROBE': 'gpu',
        }, clear=True):
            data = Path(temp)
            old = data / 'local-runtime'
            old.mkdir()
            (old / 'modern.cfg').write_text('fps_divisor=0\nfps_limit=120\n')
            runtime, flags = REFERENCE['prepare_profile'](data, 'baseline')
            self.assertNotEqual(runtime, old)
            self.assertEqual((old / 'modern.cfg').read_text(), 'fps_divisor=0\nfps_limit=120\n')
            for key in ['FFXI_FX', 'FFXI_FX_RT', 'FFXI_FX_SCENE', 'FFXI_FX_FILTER',
                        'FFXI_FX_POST_BLOOM', 'FFXI_FX_SCENE_HDR', 'FFXI_FX_WATER_LIFT']:
                self.assertEqual(os.environ[key], '0')
            self.assertEqual(os.environ['FFXI_BUNDLED_TEXTURES'], '0')
            self.assertNotIn('FFXI_PROBE', os.environ)
            self.assertEqual(Path(os.environ['FFXI_FX_FILE']), runtime / 'fx.txt')
            self.assertIn('fps_divisor=2', (runtime / 'modern.cfg').read_text())
            self.assertEqual((runtime / 'addons.cfg').read_text(), '')
            pairs = dict(zip(flags[::2], flags[1::2]))
            self.assertEqual(pairs['--nameplates'], 'off')
            self.assertEqual(pairs['--lod'], 'game')
            self.assertEqual(pairs['--draw-distance'], '1x1')
            self.assertEqual(pairs['--fps-divisor'], '2')
            self.assertEqual(list(Path(pairs['--textures']).iterdir()), [])
            self.assertEqual(pairs['--textures'], pairs['--dats'])

    def test_enhanced_profile_preserves_explicit_port_configuration(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {'FFXI_FX': '1'}, clear=True):
            data = Path(temp)
            runtime, flags = REFERENCE['prepare_profile'](data, 'enhanced')
            self.assertEqual(runtime, data / 'local-runtime')
            self.assertEqual(flags, [])
            self.assertEqual(os.environ['FFXI_FX'], '1')
            self.assertFalse((runtime / 'fx.txt').exists())

    def test_baseline_refuses_nonempty_override_directory(self):
        with tempfile.TemporaryDirectory() as temp:
            data = Path(temp)
            target = data / 'baseline-runtime/empty-overrides'
            target.mkdir(parents=True)
            (target / 'replacement.dds').write_text('test')
            with self.assertRaisesRegex(ValueError, 'must remain empty'):
                REFERENCE['prepare_profile'](data, 'baseline')

    def test_manifest_contains_only_selected_profile_data(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
            'FFXI_PASSWORD': 'synthetic-secret', 'UNRELATED_TOKEN': 'synthetic-token',
        }, clear=True):
            runtime, _ = REFERENCE['prepare_profile'](Path(temp), 'baseline')
            raw = (runtime / 'reference-profile.json').read_text()
            self.assertNotIn('synthetic-secret', raw)
            self.assertNotIn('synthetic-token', raw)
            manifest = json.loads(raw)
            self.assertEqual(manifest['profile'], 'baseline')
            self.assertFalse(manifest['live_verified'])


if __name__ == '__main__':
    unittest.main()
