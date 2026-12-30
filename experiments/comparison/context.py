"""Read-only, byte-bounded projection of a fresh native project-check."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

CHECKER = Path(__file__).resolve().parents[2] / "native/target/release/revia"
if sys.platform == "win32":
    CHECKER = CHECKER.with_suffix(".exe")


def encode(value):
    return (json.dumps(value, ensure_ascii=False, separators=(",", ":")) + "\n").encode()


def query(project, term, revision=None, source_offset=None):
    if source_offset is not None and (not revision or type(source_offset) is not int or source_offset < 0):
        raise ValueError("Source requires a revision and a nonnegative character offset")
    if not term.strip() or len(term.encode()) > 128:
        raise ValueError("Expected a module name fragment of 1-128 bytes")
    root = project.resolve(strict=True)
    checker = sha256(CHECKER.read_bytes()).hexdigest()
    checked = subprocess.run([CHECKER, "project-check", root], capture_output=True, timeout=30)
    if checked.returncode:
        raise ValueError("Native check failed. Run revia project-check for diagnostics.")
    graph = json.loads(checked.stdout)
    if graph["schema"] != "re.native-project-graph@0.1.0" or sha256(CHECKER.read_bytes()).hexdigest() != checker:
        raise ValueError("Unexpected checker or graph schema")
    if revision is not None and graph["graph_revision"] != revision:
        raise ValueError("Requested revision is stale")
    result = dict(schema="checked-modules/1", root_sha256=sha256(bytes(root)).hexdigest(),
                  graph_revision=graph["graph_revision"], checker_sha256=checker,
                  module_contains=term, max_bytes=1200, max_cards=3, truncated=False, cards=[])
    if source_offset is not None:
        result.pop("module_contains")
        result.update(schema="checked-source/1", module=term, max_cards=1, offset=source_offset)
    if len(encode(result)) > 1200:
        raise ValueError("Query exceeds encoded budget")
    for module in graph["modules"]:
        if source_offset is not None:
            if term != module["name"]:
                continue
            path = root / module["path"]
            if path.resolve(strict=True) != path or not path.is_relative_to(root) or not path.is_file():
                raise ValueError("Invalid checked source path")
            source = path.read_bytes()
            if "sha256:" + sha256(source).hexdigest() != module["source_sha256"]:
                raise ValueError("Source changed after check")
            text = source.decode("utf-8")
            if source_offset >= len(text):
                raise ValueError("Offset outside checked module")
            card = dict(path=module["path"], source_sha256=module["source_sha256"],
                        first_line=1 + text.count("\n", 0, source_offset))
            result["cards"].append(card)
            # JSON escaping and UTF-8 both affect the wire budget.
            low, high = source_offset, min(len(text), source_offset + result["max_bytes"])
            while low < high:
                end = (low + high + 1) // 2
                card["text"] = text[source_offset:end]
                if len(encode(result)) <= result["max_bytes"]:
                    low = end
                else:
                    high = end - 1
            if low == source_offset:
                raise ValueError("Source metadata exceeds encoded budget")
            card["text"] = text[source_offset:low]
            result["truncated"] = low < len(text)
            return result
        if term not in module["name"]:
            continue
        card = {k: module[k] for k in ("name", "path", "interface_digest", "source_sha256")}
        card["dependencies"] = [d["module"] for d in module["dependencies"]]
        result["cards"].append(card)
        if len(result["cards"]) > 3 or len(encode(result)) > 1200:
            result["cards"].pop()
            result["truncated"] = True
            break
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("project", type=Path)
    parser.add_argument("term")
    parser.add_argument("--revision")
    parser.add_argument("--source-offset", type=int, help="Zero-based Unicode offset in an exact module")
    try:
        sys.stdout.buffer.write(encode(query(**vars(parser.parse_args()))))
    except (ValueError, OSError, subprocess.TimeoutExpired) as error:
        parser.exit(2, f"{error}\n")
