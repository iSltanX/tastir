"""The copy of Study B's kernel is byte-identical to the original after its provenance header."""
import hashlib
import os
import sys
import unittest
from pathlib import Path

R2 = Path(__file__).resolve().parents[1]
ORIGINAL_SHA256 = 'e2b7a80ca3c647843829fcc2589c306c93708ee94edc0f263029cdfc7c2ff0fe'
MARKER = b'# --- verbatim below ---\n'


class Provenance(unittest.TestCase):
    def body(self):
        b = (R2 / 'tastir_r2/lattice_b.py').read_bytes()
        return b[b.index(MARKER) + len(MARKER):]

    def test_verbatim_hash(self):
        self.assertEqual(hashlib.sha256(self.body()).hexdigest(), ORIGINAL_SHA256)

    def test_same_bytes_as_archive_when_present(self):
        root = Path(os.environ.get('TASTIR_RESEARCH_ROOT', R2.parents[0]))
        src = root / 'archive/study-b/lattice.py'
        if not src.exists():
            self.skipTest('research archive not present (set TASTIR_RESEARCH_ROOT)')
        self.assertEqual(src.read_bytes(), self.body())


if __name__ == '__main__':
    unittest.main()
