#!/usr/bin/env python3
"""Validate release guards without starting the daemon or touching device nodes."""
import importlib.util
import pathlib
import struct
import sys
import tempfile
import unittest
ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import build

def elf(machine=183, interpreter=False):
    data = bytearray(120)
    data[:6] = b'\x7fELF\x02\x01'
    struct.pack_into('<H', data, 18, machine)
    struct.pack_into('<Q', data, 32, 64)
    struct.pack_into('<HH', data, 54, 56, 1)
    struct.pack_into('<I', data, 64, 3 if interpreter else 1)
    return bytes(data)

class Packaging(unittest.TestCase):
    def test_static_aarch64(self):
        build.validate('bin/feather', elf())
    def test_wrong_architecture(self):
        with self.assertRaises(SystemExit): build.validate('bin/feather', elf(62))
    def test_interpreter_rejected(self):
        with self.assertRaises(SystemExit): build.validate('bin/feather', elf(interpreter=True))
    def test_invalid_program_header(self):
        with self.assertRaises(SystemExit): build.validate('bin/feather', elf()[:70])
    def test_missing_elf(self):
        with self.assertRaises(SystemExit): build.validate('bin/feather', b'#!/bin/sh\n')
    def test_text_normalization(self):
        with tempfile.TemporaryDirectory() as directory:
            path = pathlib.Path(directory) / 'sample.sh'
            path.write_bytes(b'\xef\xbb\xbf#!/system/bin/sh\r\nexit 0\r\n')
            data, changed = build.load('sample.sh', path)
            self.assertTrue(changed)
            self.assertEqual(data, b'#!/system/bin/sh\nexit 0\n')
    def test_rust_sources_bound(self):
        from tools import build_info
        self.assertEqual(len(build_info.source_digest()), 64)

if __name__ == '__main__': unittest.main(verbosity=2)
