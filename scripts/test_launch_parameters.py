"""Launch contracts without starting clients or exposing private credentials."""
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import socket
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]


def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / 'scripts' / f'{name}.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class LaunchParameters(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.credentials = self.root / 'private.json'
        self.credentials.write_text(json.dumps({'user': 'account', 'password': 'secret-value'}))
        self.credentials.chmod(0o600)

    def reference(self, args=(), env=None):
        module = load('run-reference')
        module.DATA = self.root
        with patch.dict(os.environ, env or {}, clear=True), \
                patch('sys.argv', ['run-reference', '--credentials', str(self.credentials), *args]), \
                patch.object(module.os, 'chdir'), patch.object(module.os, 'execv') as execute, \
                patch.object(module, 'keep_user_focus', lambda: None), \
                patch.object(module, 'admit', lambda kind: None), \
                patch.object(module, 'control_port_free', lambda port: True), \
                patch.object(module, 'choose_control_port', lambda environ, pid: (54300, None)):
            module.main()
            return execute.call_args.args[1], dict(os.environ)

    def test_reference_refuses_a_control_port_another_reference_holds(self):
        module = load('run-reference')
        module.DATA = self.root
        with socket.socket() as other:
            other.bind(('127.0.0.1', 0))
            other.listen()
            port = other.getsockname()[1]
            self.assertFalse(module.control_port_free(port))
            leases = str(self.root / 'leases')
            with patch.dict(os.environ, {'XI_CONTROL_PORT': str(port), 'KULUU_LEASE_DIR': leases}, clear=True), \
                    patch('sys.argv', ['run-reference', '--credentials', str(self.credentials)]), \
                    patch.object(module.os, 'chdir'), patch.object(module.os, 'execv') as execute, \
                    patch.object(module, 'keep_user_focus', lambda: None), \
                    patch.object(module, 'admit', lambda kind: None), \
                    contextlib.redirect_stderr(io.StringIO()) as note:
                self.assertEqual(module.main(), 2)
            execute.assert_not_called()
            self.assertIn(f'control port {port} is in use', note.getvalue())
        self.assertTrue(module.control_port_free(port))

    def test_reference_account_character_and_agreement_are_independent(self):
        argv, env = self.reference(['--character', 'Launchtwo'])
        self.assertEqual(argv[argv.index('--user') + 1], 'account')
        self.assertEqual(env['FFXI_CHARACTER'], 'Launchtwo')
        self.assertEqual(env['FFXI_PASSWORD'], 'secret-value')
        self.assertNotIn('secret-value', argv)
        self.assertEqual(env['FFXI_ACCEPT_AGREEMENT'], '0')

    def test_reference_window_and_ui_resolution_registry(self):
        def registry():
            return (self.root / 'windowed.reg').read_text()
        self.reference()
        self.assertIn('"0001"=dword:00000500\n"0002"=dword:000002d0', registry())
        self.assertIn('"0037"=dword:00000500\n"0038"=dword:000002d0', registry())
        self.reference(['--window', '1728x1080'])
        self.assertIn('"0003"=dword:000006c0\n"0004"=dword:00000438', registry())
        self.assertIn('"0037"=dword:000006c0\n"0038"=dword:00000438', registry())
        self.reference(['--window', '1728x1080', '--ui', '1280x720'])
        self.assertIn('"0001"=dword:000006c0', registry())
        self.assertIn('"0037"=dword:00000500\n"0038"=dword:000002d0', registry())
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            self.reference(['--window', '0x720'])

    def test_reference_environment_and_explicit_precedence(self):
        _, env = self.reference(['--character', 'Launchone', '--no-skip-agreement'],
                                {'FFXI_CHARACTER': 'Launchtwo', 'FFXI_ACCEPT_AGREEMENT': '1'})
        self.assertEqual(env['FFXI_CHARACTER'], 'Launchone')
        self.assertEqual(env['FFXI_ACCEPT_AGREEMENT'], '0')
        _, env = self.reference(env={'FFXI_CHARACTER': 'Launchtwo', 'FFXI_ACCEPT_AGREEMENT': '1'})
        self.assertEqual(env['FFXI_CHARACTER'], 'Launchtwo')
        self.assertEqual(env['FFXI_ACCEPT_AGREEMENT'], '1')
        for flag in ['--accept-agreement', '--skip-agreement']:
            _, env = self.reference([flag])
            self.assertEqual(env['FFXI_ACCEPT_AGREEMENT'], '1')
            self.assertEqual(env['FFXI_CHARACTER'], '')

    def test_reference_refuses_public_credentials_and_sanitizes_invalid_json(self):
        self.credentials.chmod(0o644)
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            self.reference()
        self.credentials.chmod(0o600)
        self.credentials.write_text('secret-value invalid json')
        output = io.StringIO()
        with contextlib.redirect_stderr(output), self.assertRaises(SystemExit):
            self.reference()
        self.assertNotIn('secret-value', output.getvalue())

    def native(self, args=(), env=None):
        module = load('run-client')
        certificate = self.root / 'cert'
        certificate.write_text('test')
        with patch.dict(os.environ, env or {}, clear=True), \
                patch('sys.argv', ['run-client', '--certificate', str(certificate), '--game', str(self.root), *args]), \
                patch.object(module.ssl, 'PEM_cert_to_DER_cert', return_value=b'der'), \
                patch.object(module.subprocess, 'run', return_value=SimpleNamespace(stdout=b'spki')), \
                patch.object(module.os, 'chdir'), patch.object(module.os, 'execve') as execute, \
                patch.object(module, 'keep_user_focus', lambda: None), \
                patch.object(module, 'admit', lambda kind: None):
            module.main()
            return execute.call_args.args[1:]

    def test_native_environment_credentials_and_character(self):
        argv, env = self.native(env={'KULUU_CREDENTIALS_FILE': str(self.credentials), 'KULUU_CHARACTER': 'Launchtwo'})
        self.assertEqual(env['KULUU_CREDENTIALS_FILE'], str(self.credentials.resolve()))
        self.assertEqual(argv[argv.index('--character') + 1], 'Launchtwo')
        self.assertNotIn('secret-value', argv)
        self.assertNotIn('FFXI_PASSWORD', env)

    def test_native_explicit_character_overrides_environment(self):
        argv, _ = self.native(['--character', 'Launchone'], {'KULUU_CHARACTER': 'Launchtwo'})
        self.assertEqual(argv[argv.index('--character') + 1], 'Launchone')
        argv, env = self.native()
        self.assertNotIn('--character', argv)
        self.assertNotIn('KULUU_CREDENTIALS_FILE', env)


if __name__ == '__main__':
    unittest.main()
