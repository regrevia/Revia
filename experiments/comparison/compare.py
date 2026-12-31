"""Offline controls and cold-process baseline observations. No parity verdict."""
import argparse
import hashlib
import json
from pathlib import Path
import platform
from statistics import median
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter_ns


def compare(candidate, baseline, equivalent):
    if not candidate or not baseline or any(type(t) is not int or t <= 0 for t in candidate + baseline):
        return "not_evaluated"
    if equivalent is not True:
        return "fault-observed"
    return "slowdown" if median(candidate) > median(baseline) else "inconclusive"


def timing(candidate, baseline, equivalent):
    control = compare(candidate, baseline, equivalent)
    result = dict(control=control, ratio=None, interval=None)
    if control in ("not_evaluated", "fault-observed"):
        return result
    result["ratio"] = median(candidate) / median(baseline)
    if len(candidate) == len(baseline) == 10:
        a, b = sorted(candidate), sorted(baseline)
        result["interval"] = [a[1] / b[-2], a[-2] / b[1]]
        if result["interval"][0] <= 1:
            result["control"] = "inconclusive"
    return result


def churn(rows):
    """Detect nondecreasing growth in a consecutive synthetic observation window."""
    if len(rows) < 5 or any(not isinstance(row, dict) for row in rows):
        return "not_evaluated"
    growth = False
    for field in ("tasks", "descriptors", "rss"):
        values = [row.get(field) for row in rows]
        if any(type(n) is not int or n < 0 for n in values):
            return "not_evaluated"
        if any(type(row.get("tick")) is not int or row["tick"] != i for i, row in enumerate(rows)):
            return "not_evaluated"
        growth |= values[-1] > values[0] and all(a <= b for a, b in zip(values, values[1:]))
    return "fault-observed" if growth else "verified-only"


def trials(rows, expected, revision, *, planned=None):
    if type(expected) is not int or not 0 < expected or len(rows) > expected or not revision:
        raise ValueError("Invalid study denominator or revision")
    if planned is not None:
        ids = [row.get("trial_id") for row in rows]
        if (any(not isinstance(key, str) or not key.strip() for key in [*planned, *ids])
                or len(planned) != expected or len(set(planned)) != expected
                or len(set(ids)) != len(ids) or not set(ids) <= set(planned)):
            raise ValueError("Invalid trial identity or plan")
    passed = sum(row.get("hidden_tests") is True and row.get("effects_match") is True
                 and row.get("revision") == revision for row in rows)
    tokens = [row.get("tokens") for row in rows]
    known = len(rows) == expected and all(type(n) is int and n >= 0 for n in tokens)
    return dict(expected=expected, passed=passed, failed=len(rows)-passed,
                missing=expected-len(rows), tokens=sum(tokens) if known else None)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def measure(mode, power, cpu):
    root = Path(__file__).resolve().parents[2]
    fixture = (root / "test/fixtures/minimal-std-native.json").read_bytes()
    if digest(fixture) != "ba07e3d4b4254851fded616421b447398215a5ff3fc7056ee80d06958bafd461":
        raise ValueError("Recheck the changed corpus before timing")
    corpus = json.loads(fixture)
    case, = [c for c in corpus["cases"] if c["id"] == "MINIMAL-STD-TEXT-SCALAR-COUNT"]
    data = case["parameter_witness"]["parameters"][0]["value"]["value"].encode()
    expected = (str(len(data.decode())) + "\n").encode()
    result = dict(schema="scalar-cold/2", revision=output("git", "rev-parse", "HEAD"),
                  case=case["id"], cpu=cpu, power=power, warmups=1, samples=10,
                  revia="minimal-std-only", parity="pending", runs={})
    with TemporaryDirectory() as tmp:
        work = Path(tmp)
        builds = {
            "rust": (["cargo", "build", "--release", "--locked", "--offline", "--target-dir", "out"],
                     "./out/release/scalar", output("rustc", "--version")),
            "go": (["go", "build", "-trimpath", "-o", "goscalar", "scalar.go"],
                   "./goscalar", output("go", "version")),
        }
        (work / "scalar.go").write_bytes(Path("scalar.go").read_bytes())
        builds["revia-core"] = (builds["rust"][0], "./out/release/revia-scalar", output("rustc", "--version"))
        for language, (build, command, version) in builds.items():
            start = perf_counter_ns()
            if language == "rust":
                subprocess.run([*build[:-1], work / "out"], check=True, timeout=180)
            elif language == "go":
                subprocess.run(build, cwd=work, check=True, timeout=120)
            build_ns = perf_counter_ns() - start
            if language == "revia-core":
                build_ns = result["runs"]["rust"]["build_ns"]
            args = [command] + ([corpus["graph_revision"]] if language == "revia-core" else [])
            samples = []
            for i in range(11):
                start = perf_counter_ns()
                proc = subprocess.run(args, cwd=work, input=data, capture_output=True, timeout=5)
                elapsed = perf_counter_ns() - start
                if proc.returncode or proc.stdout != expected or proc.stderr:
                    raise ValueError(f"{language} output mismatch on sample {i}")
                if i:
                    samples.append(elapsed)
            record = dict(schema="revia.comparison-record@1.0.0", implementation=language,
                          version=version, asset_sha256=digest((work / command).read_bytes()),
                          environment=dict(os=platform.system(), target=platform.machine(), execution_mode=mode),
                          task_sha256=digest(fixture), input_sha256=digest(data), command=args,
                          exit_status=proc.returncode, limitations=["Cold process with pipes; Rust build shared with Revia core; no full graph receipts",
                          "No declared file effects; filesystem not monitored"],
                          outcome=dict(stdout_sha256=digest(proc.stdout), stderr_sha256=digest(proc.stderr),
                                       result_sha256=digest(expected.strip()), effect_tree_sha256=digest(b"{}")))
            result["runs"][language] = dict(record=record, build=build, build_ns=build_ns,
                                             cold_ns=samples, median_ns=median(samples))
    for baseline in ("rust", "go"):
        candidate, reference = result["runs"]["revia-core"], result["runs"][baseline]
        equivalent = candidate["record"]["outcome"] == reference["record"]["outcome"]
        reference.update(timing(candidate["cold_ns"], reference["cold_ns"], equivalent))
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--mode", choices=["native", "virtualized-native", "emulated"], required=True)
    parser.add_argument("--power", required=True)
    parser.add_argument("--cpu", required=True)
    print(json.dumps(measure(**vars(parser.parse_args())), indent=2))
