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

    def test_source_requires_revision_and_exact_module(self):
        revision = query(PROJECT, "api")["graph_revision"]
        with self.assertRaisesRegex(ValueError, "revision"):
            query(PROJECT, "agent.expense.api", source_offset=0)
        with self.assertRaisesRegex(ValueError, "stale"):
            query(PROJECT, "agent.expense.api", "old", source_offset=0)
        self.assertFalse(query(PROJECT, "api", revision, source_offset=0)["cards"])
        offset = (PROJECT / "modules/api.re").read_bytes().decode().index("export serve")
        result = query(PROJECT, "agent.expense.api", revision, source_offset=offset)
        self.assertEqual(result["cards"][0]["text"].splitlines()[0], "export serve")
        self.assertIn("db.write@0.1.0", result["cards"][0]["text"].splitlines()[1])
        self.assertEqual(result["cards"][0]["first_line"], 4)
        self.assertLessEqual(len(encode(result)), result["max_bytes"])

    def test_source_changed_after_check_is_rejected(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as tmp:
            project = Path(tmp) / "project"
            shutil.copytree(PROJECT, project)
            revision = query(project, "api")["graph_revision"]
            run = subprocess.run

            def edit(*args, **kwargs):
                checked = run(*args, **kwargs)
                (project / "modules/api.re").write_text("edited after check")
                return checked

            with patch("context.subprocess.run", side_effect=edit):
                with self.assertRaisesRegex(ValueError, "changed"):
                    query(project, "agent.expense.api", revision, source_offset=0)

    def test_source_pages_reconstruct_only_the_requested_module(self):
        revision = query(PROJECT, "intake")["graph_revision"]
        text = ""
        while True:
            result = query(PROJECT, "agent.expense.intake", revision, source_offset=len(text))
            self.assertLessEqual(len(encode(result)), 1200)
            page = result["cards"][0]["text"]
            self.assertTrue(page)
            text += page
            if not result["truncated"]:
                break
        self.assertEqual(text, (PROJECT / "modules/intake.re").read_bytes().decode())
