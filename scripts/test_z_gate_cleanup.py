"""Final check after the offline gate suite has cleaned up its resources."""
import unittest

from scripts.gate_test_resources import CHILDREN, TEMP_DIRS


class GateResourceCleanupTests(unittest.TestCase):
    def test_no_test_directories_or_child_processes_remain(self):
        self.assertTrue(TEMP_DIRS, "run this check after the gate test modules")
        self.assertTrue(CHILDREN, "the timeout test must run before this check")
        self.assertEqual([str(path) for path in TEMP_DIRS if path.exists()], [])
        self.assertEqual([child.pid for child in CHILDREN if child.poll() is None], [])
