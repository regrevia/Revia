from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from context import CHECKER, query, encode

PROJECT = Path(__file__).resolve().parents[2] / "examples/agent-expense-review"


class CheckedContext(unittest.TestCase):
    def test_budget_miss_and_scope(self):
        many = query(PROJECT, "expense")
        self.assertTrue(many["truncated"])
        self.assertLessEqual(len(many["cards"]), 3)
        self.assertLessEqual(len(encode(many)), 1200)
        self.assertEqual(query(PROJECT, "missing")["cards"], [])
        api = query(PROJECT, "expense.api")
        self.assertFalse(api["truncated"])
        self.assertEqual(api["cards"][0]["dependencies"], ["agent.expense.approval"])
        self.assertNotIn("HANDOFF", str(api))

    def test_stale_and_unchecked_input_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = Path(tmp) / "project"
            shutil.copytree(PROJECT, project)
            before = query(project, "domain")
            source = project / "modules/api.re"
            source.write_text(source.read_text().replace("export serve", "export serve2"))
            subprocess.run([CHECKER, "project-reseal", project], check=True, capture_output=True)
            self.assertNotEqual(query(project, "domain")["graph_revision"], before["graph_revision"])
            with self.assertRaisesRegex(ValueError, "stale"):
                query(project, "domain", before["graph_revision"])
            (project / "modules/domain.re").write_text("broken")
            with self.assertRaisesRegex(ValueError, "check failed"):
                query(project, "domain", before["graph_revision"])
