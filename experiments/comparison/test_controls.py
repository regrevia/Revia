import unittest
from compare import compare, churn, trials


class Controls(unittest.TestCase):
    def test_semantics_before_timing(self):
        self.assertEqual(compare([1], [], True), "not_evaluated")
        self.assertEqual(compare([1], [2], False), "fault-observed")
        self.assertEqual(compare([3], [2], True), "slowdown")
        self.assertEqual(compare([1], [2], True), "inconclusive")

    def test_churn(self):
        rows = [dict(tick=i, tasks=2, descriptors=7, rss=1024) for i in range(5)]
        self.assertEqual(churn(rows), "verified-only")
        self.assertEqual(churn(rows[:2] + rows[3:]), "not_evaluated")
        self.assertEqual(churn(rows + rows[-1:]), "not_evaluated")
        for field in ("tasks", "descriptors", "rss"):
            growing = [{**r, field: r[field] + r["tick"]} for r in rows]
            self.assertEqual(churn(growing), "fault-observed")

    def test_failed_and_missing_trials_stay_in_denominator(self):
        clean = dict(hidden_tests=True, effects_match=True, revision="current", tokens=12)
        samples = [clean, {**clean, "effects_match": False}, {**clean, "revision": "old"}]
        self.assertEqual(trials(samples, 4, "current"),
                         dict(expected=4, passed=1, failed=2, missing=1, tokens=None))
        self.assertIsNone(trials([{**clean, "tokens": None}], 1, "current")["tokens"])
        self.assertEqual(trials([clean], 1, "current")["tokens"], 12)

    def test_ratio_needs_matching_results_and_a_baseline(self):
        from compare import timing
        fast = timing([10] * 10, [10] * 10, True)
        slow = timing([20] * 10, [10] * 10, True)
        self.assertGreater(slow["ratio"], fast["ratio"])
        self.assertEqual(slow["control"], "slowdown")
        self.assertEqual(slow["interval"], [2, 2])
        self.assertIsNone(timing([1], [], True)["ratio"])
        self.assertIsNone(timing([1], [10], False)["ratio"])
        self.assertIsNone(timing([1], [10], True)["interval"])

    def test_growth_with_plateaus_and_invalid_windows(self):
        rows = [dict(tick=i, tasks=2, descriptors=7, rss=1024+i//2) for i in range(5)]
        self.assertEqual(churn(rows), "fault-observed")
        self.assertEqual(churn(rows + [None]), "not_evaluated")
        self.assertEqual(churn(rows[1:]+[rows[-1]]), "not_evaluated")

    def test_duplicate_or_unknown_trial_cannot_replace_missing_trial(self):
        row = dict(trial_id="a", hidden_tests=True, effects_match=True, revision="r", tokens=2)
        for other in ("a", "unknown", None):
            with self.assertRaises(ValueError):
                trials([row, {**row, "trial_id": other}], 2, "r", planned=["a", "b"])
        self.assertEqual(trials([row], 2, "r", planned=["a", "b"])["missing"], 1)
