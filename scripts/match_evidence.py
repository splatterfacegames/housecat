"""Lossless L01-04A input registry. No execution, dispatch or certification API."""
from __future__ import annotations

import csv
import hashlib
import io
import json
import re
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath, PureWindowsPath


RIVALS = ("cafetran", "crowdin", "memoq", "omegat", "phrase", "smartcat",
          "swordfish", "trados", "transit", "weblate", "wordfast")
TABLE_FILES = {"gates": "gates.csv", "cases": "cases.csv",
               "sources": "source-map.csv", "profiles": "applicability.csv"}
SOURCE_FILES = {"ATTACK_PLAN.md", "MATCH_PLAN.md",
                "docs/implementation/attack/ledger-contract-v2.md",
                "docs/implementation/attack/packets/L01-04A.md",
                "docs/competitive/requirements.csv", "docs/competitive/requirements-counts.json"}
SOURCE_FILES.update("docs/competitive/" + rid + ".md" for rid in RIVALS)
ID_FIELDS = {"gates": "gate_id", "cases": "case_id", "profiles": "applicability_id"}
KNOWN_DIFFERENCES = {
    "M05": "CT-M-task-time specifies 15% time improvement; reconcile the programme's 20% time AND 20% action reduction without weakening either recorded predicate.",
    "M07": "CT-M-resources specifies 2GiB/5s at 1m TUs/100k segments; retain M07's 1GB budget and separate 10k-project startup and 10MB import workloads.",
    "M12": "CT-M-privacy specifies 15% setup-time improvement; the programme retains the distinct 20% setup/migration requirement.",
    "M18": "CT-M-cost specifies 15% monthly cost improvement; retain the distinct 25% three-year cost and onboarding obligations.",
}


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def fingerprint(value) -> str:
    """Record identity/content digest; file byte pins are checked separately."""
    return sha256(json.dumps(value, ensure_ascii=False, sort_keys=True,
                             separators=(",", ":")).encode("utf-8"))


def accepted_hashes(pin):
    """Only enumerated exact bytes are accepted; no newline transformation."""
    variants = pin["accepted_byte_variants"]
    if not isinstance(variants, list) or not variants:
        raise ValueError("nonempty explicit byte variants required")
    digests = []
    for variant in variants:
        digest = variant["sha256"]
        if (not isinstance(digest, str) or re.fullmatch(r"[0-9a-f]{64}", digest) is None
                or not isinstance(variant["provenance"], list) or not variant["provenance"]
                or not all(isinstance(p, str) and p for p in variant["provenance"])):
            raise ValueError("variant requires SHA256 and explicit checkout provenance")
        digests.append(digest)
    if len(set(digests)) != len(digests):
        raise ValueError("duplicate byte variant")
    return set(digests)


def error(code, location, message):
    return {"code": code, "location": str(location), "message": str(message)}


def input_path(root: Path, value: str) -> Path:
    """Portable repository-relative paths only, including after symlink resolution."""
    if (not isinstance(value, str) or not value or "\\" in value or ":" in value
            or PurePosixPath(value).is_absolute() or PureWindowsPath(value).drive
            or any(p in ("", ".", "..") for p in value.split("/"))):
        raise ValueError("expected a nonescaping repository-relative POSIX path")
    resolved = (root / value).resolve()
    if not resolved.is_relative_to(root.resolve()):
        raise ValueError("resolved input escapes repository root")
    return resolved


def decode_json(data):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError("duplicate JSON key: " + key)
            result[key] = value
        return result
    return json.loads(data.decode("utf-8-sig"), object_pairs_hook=unique,
                      parse_constant=lambda value: (_ for _ in ()).throw(ValueError(value)))


def decode_csv(data):
    reader = csv.DictReader(io.StringIO(data.decode("utf-8-sig"), newline=""))
    headers = reader.fieldnames
    if not headers or len(headers) != len(set(headers)):
        raise ValueError("missing or duplicate CSV columns")
    rows = list(reader)
    if any(None in row or any(value is None for value in row.values()) for row in rows):
        raise ValueError("CSV row width differs from header")
    return headers, rows


def membership(tables):
    """An independently pinned expected set, never derived from observations."""
    result = {}
    for kind, rows in tables.items():
        ids = ([row[ID_FIELDS[kind]] for row in rows] if kind in ID_FIELDS
               else [fingerprint(row) for row in rows])
        result[kind] = {"members": sorted(ids), "records_sha256_variants": [fingerprint(rows)]}
    return result


def residual_obligations(plan_bytes):
    """Retain all plan text by section plus each exact M01-M18 table row.

    This indexes unresolved reconciliation, not new narrowed acceptance gates.
    Historical exclusions/ownership are preserved for reconciliation under ATTACK.
    """
    obligations = []
    for path, prefix in (("ATTACK_PLAN.md", "ATTACK"), ("MATCH_PLAN.md", "MATCH")):
        data = plan_bytes[path]
        lines = data.decode("utf-8").splitlines(keepends=True)
        starts = [0] + [i for i, line in enumerate(lines) if line.startswith("## ")]
        for ordinal, start in enumerate(starts):
            stop = starts[ordinal + 1] if ordinal + 1 < len(starts) else len(lines)
            text = "".join(lines[start:stop])
            obligations.append({
                "obligation_id": f"{prefix}-S{ordinal:02}", "relevance": "required",
                "state": "unresolved-reconciliation", "source_path": path,
                "section": lines[start].rstrip("\r\n"), "start_line": start + 1,
                "end_line": stop, "source_file_sha256": sha256(data),
                "source_text": text, "source_text_sha256": sha256(text.encode("utf-8")),
                "resolution": "Exact job/case/metric/dispatch crosswalk remains required. ATTACK supersedes historical execution ownership and exclusions; this source record authorizes no scope reduction.",
            })
        if prefix == "MATCH":
            for i, line in enumerate(lines):
                match = re.match(r"\| (M\d{2}) \|", line)
                if match:
                    mid = match[1]
                    obligations.append({
                        "obligation_id": mid, "relevance": "required",
                        "state": "unresolved-reconciliation", "source_path": path,
                        "section": "## 4. Benchmark contract and scorecard / " + mid,
                        "start_line": i + 1, "end_line": i + 1,
                        "source_file_sha256": sha256(data), "source_text": line,
                        "source_text_sha256": sha256(line.encode("utf-8")),
                        "resolution": KNOWN_DIFFERENCES.get(mid, "Reconcile every match/exceed predicate, workload and guardrail with exact rival cases; no suffix-based equivalence or completeness inferred."),
                    })
    return obligations


@dataclass
class Programme:
    root: Path
    manifest: dict = field(default_factory=dict)
    rivals: dict = field(default_factory=dict)
    protocols: dict = field(default_factory=dict)
    inputs: dict = field(default_factory=dict)
    load_errors: list = field(default_factory=list)
    # Retained original bytes anchor later in-memory edits as well as disk edits.
    manifest_bytes: bytes = b""
    manifest_path: Path | None = None

    def indexes(self):
        """Views retain complete records; source identities have multiple edges.

        Call validate_programme first: dictionaries cannot represent duplicate IDs.
        Views are not evidence and must not be used after a failed validation.
        """
        result = {"gates": {}, "cases": {}, "profiles": {}, "sources": defaultdict(list)}
        for rid, protocol in self.protocols.items():
            for kind, rows in protocol["tables"].items():
                for row in rows:
                    if kind == "sources":
                        result[kind][(rid, row["source_id"])].append(row)
                    else:
                        key = row[ID_FIELDS[kind]]
                        result[kind][(rid, key) if kind == "profiles" else key] = row
        return result


def load_programme(manifest_path) -> Programme:
    """Load complete records and raw inputs; errors stay structured on Programme.

    The manifest lives in <repository>/benchmarks and declares root '..'. Input
    paths are resolved from that root, never from the caller's working directory.
    No subprocess, remote operation, product test or authoring builder is invoked.
    """
    path = Path(manifest_path).resolve()
    programme = Programme(root=path.parent.parent, manifest_path=path)
    try:
        programme.manifest_bytes = path.read_bytes()
        programme.manifest = decode_json(programme.manifest_bytes)
        if programme.manifest["repository_root"] != ".." or path.parent.name != "benchmarks":
            raise ValueError("manifest must be in benchmarks with repository_root '..'")
    except (OSError, ValueError, KeyError, TypeError) as exc:
        programme.load_errors.append(error("manifest", path, exc))
        return programme

    def read(pin):
        name = pin["path"]
        try:
            data = input_path(programme.root, name).read_bytes()
            programme.inputs[name] = data
            if sha256(data) not in accepted_hashes(pin):
                programme.load_errors.append(error("file_hash", name, "exact bytes differ from pin"))
            return data
        except (OSError, ValueError, KeyError, TypeError) as exc:
            programme.load_errors.append(error("input", name, exc))
            return None

    try:
        data = read(programme.manifest["rivals_file"])
        if data is None:
            return programme
        programme.rivals = decode_json(data)
        for pin in programme.manifest["source_files"]:
            read(pin)
        for rival in programme.rivals["rivals"]:
            rid = rival["rival_id"]
            if rid in programme.protocols:
                programme.load_errors.append(error("duplicate_rival", rid, "duplicate protocol"))
                continue
            tables, headers = {}, {}
            for pin in rival["files"]:
                read(pin)
            for kind, name in rival["tables"].items():
                input_path(programme.root, name)
                headers[kind], tables[kind] = decode_csv(programme.inputs[name])
            programme.protocols[rid] = {"tables": tables, "headers": headers}
    except (OSError, ValueError, KeyError, TypeError, csv.Error) as exc:
        programme.load_errors.append(error("registry_shape", path, exc))
    return programme


def validate_programme(programme: Programme) -> dict:
    """Return {valid, errors, summary}; valid means pinned input structure only."""
    errors = list(programme.load_errors)

    def require(condition, code, location, message):
        if not condition:
            errors.append(error(code, location, message))

    summary = {"programme_denominator_complete": False, "certification_available": False,
               "dispatch_ready": False, "successful_observations": 0,
               "validation_scope": "pinned authoring inputs only"}
    if errors:
        return {"valid": False, "errors": errors, "summary": summary}
    try:
        m, registry = programme.manifest, programme.rivals
        require(m == decode_json(programme.manifest_bytes), "manifest_mutation", "manifest", "loaded manifest changed in memory")
        require(programme.manifest_path.read_bytes() == programme.manifest_bytes,
                "manifest_mutation", "manifest", "manifest changed on disk after loading")
        require(m["schema"] == registry["schema"] == "housecat-programme-inputs-v1", "schema", "manifest", "unsupported schema")
        require(m["programme_denominator_complete"] is False, "false_completeness", "manifest", "programme reconciliation remains open")
        require(m["certification_available"] is False and m["dispatch_ready"] is False,
                "false_claim", "manifest", "no certification or dispatch evaluator exists")
        require(m["successful_observations"] == 0 and m["observations"] == [], "false_claim", "manifest", "authoring has no observations")
        require(m["expected_rivals"] == list(RIVALS), "rival_membership", "manifest", "all eleven rivals, including CafeTran, required")
        ids = [r["rival_id"] for r in registry["rivals"]]
        require(Counter(ids) == Counter(RIVALS) and set(programme.protocols) == set(RIVALS),
                "rival_membership", "rivals", "missing or duplicate rival")
        require(set(m["expected_membership"]) == set(RIVALS), "expected_membership", "manifest", "expected membership cannot be reduced")
        require(Counter(p["path"] for p in m["source_files"]) == Counter(SOURCE_FILES),
                "source_file_membership", "manifest", "exact source file set required")
        require(m["rivals_file"]["path"] == "benchmarks/rivals.json", "registry_path", "manifest", "explicit rival registry required")
        for pin in [m["rivals_file"]] + m["source_files"] + [p for r in registry["rivals"] for p in r["files"]]:
            name = pin["path"]
            path = input_path(programme.root, name)
            require(sha256(path.read_bytes()) in accepted_hashes(pin), "file_hash", name, "current input bytes not an explicit accepted variant")
            require(sha256(programme.inputs[name]) in accepted_hashes(pin), "input_mutation", name, "loaded raw input bytes not an accepted variant")
        require(registry == decode_json(programme.inputs[m["rivals_file"]["path"]]),
                "registry_mutation", "rivals", "loaded rival registry changed")
        _, inventory = decode_csv(programme.inputs["docs/competitive/requirements.csv"])
        original_ids = [row["requirement_id"] for row in inventory]
        require(len(original_ids) == len(set(original_ids)) == 424, "source_inventory", "inventory", "original 424 unique IDs required")
        require(sorted(original_ids) == m["original_source_ids"], "source_inventory", "manifest", "exact original source membership changed")
        plan_pins = {pin["path"]: pin for pin in m["source_files"]}
        canonical_plans = {path: text.encode("utf-8") for path, text in m["canonical_plan_text"].items()}
        require(set(canonical_plans) == {"ATTACK_PLAN.md", "MATCH_PLAN.md"}, "plan_sources", "manifest", "both canonical plan sources required")
        for path, data in canonical_plans.items():
            require(sha256(data) == plan_pins[path]["git_blob_sha256"]
                    and sha256(data) in accepted_hashes(plan_pins[path]),
                    "plan_sources", path, "canonical plan text must equal its pinned Git blob")
        residual = residual_obligations(canonical_plans)
        require(m["residual_obligations"] == residual, "residual_obligations", "manifest", "full plan sections and exact M01-M18 obligations required")
        require({x["obligation_id"] for x in residual if re.fullmatch(r"M\d{2}", x["obligation_id"])} == {f"M{i:02}" for i in range(1, 19)},
                "metric_obligations", "manifest", "all M01-M18 required")
        gates, cases, profiles, sources = {}, {}, {}, defaultdict(list)
        rival_gates, rival_cases = {}, {}
        scope_gates, scope_cases, typed_edges, typed_memberships = [], [], 0, 0
        counts, owners, branches = Counter(), Counter(), Counter()
        adjacency = defaultdict(set)
        for rival in registry["rivals"]:
            rid = rival["rival_id"]
            expected_dir = ("tests/acceptance/competitive/ledger-pilot" if rid == "cafetran"
                            else "tests/acceptance/competitive/rival-ledgers/" + rid)
            require(rival["directory"] == expected_dir, "protocol_path", rid, "wrong rival directory")
            directory = input_path(programme.root, rival["directory"])
            pinned = [x["path"] for x in rival["files"]]
            actual = sorted(p.relative_to(programme.root).as_posix() for p in directory.rglob("*") if p.is_file())
            require(sorted(pinned) == actual and len(set(pinned)) == len(pinned),
                    "input_membership", rid, "complete protocol file set differs")
            expected_tables = {kind: expected_dir + "/" + ("cafetran-gates.csv" if rid == "cafetran" and kind == "gates" else file)
                               for kind, file in TABLE_FILES.items()}
            require(rival["tables"] == expected_tables, "table_mapping", rid, "wrong accepted table filenames")
            require(re.fullmatch(r"[0-9a-f]{40}", rival["accepted_authoring_source_commit"]) is not None,
                    "provenance", rid, "full authoring source commit required")
            review = rival["review_provenance"]
            require(review["scope"] == "authoring-only" and bool(review["limitations"]), "provenance", rid, "review scope and limitations required")
            input_path(programme.root, review["source_path"])
            require(re.fullmatch(r"[0-9a-f]{40}", review["source_commit"]) is not None
                    and sha256(review["source_text"].encode("utf-8")) == review["source_text_sha256"],
                    "provenance", rid, "invalid immutable review reference")
            tables = programme.protocols[rid]["tables"]
            require(set(tables) == set(TABLE_FILES), "table_membership", rid, "all four tables required")
            actual_members = membership(tables)
            expected_members = m["expected_membership"][rid]
            require(set(actual_members) == set(expected_members) and all(
                actual_members[kind]["members"] == expected_members[kind]["members"]
                and actual_members[kind]["records_sha256_variants"][0] in expected_members[kind]["records_sha256_variants"]
                for kind in actual_members), "record_membership", rid, "missing, duplicate or changed accepted records")
            for kind, name in expected_tables.items():
                headers, rows = decode_csv(programme.inputs[name])
                require(headers == m["columns"][kind] == programme.protocols[rid]["headers"][kind], "columns", rid + "/" + kind, "CSV schema changed")
                require(rows == tables[kind], "record_mutation", rid + "/" + kind, "loaded records must retain every original field")
            rival_gates[rid] = {r["gate_id"] for r in tables["gates"]}
            rival_cases[rid] = {r["case_id"] for r in tables["cases"]}
            for row in tables["profiles"]:
                key = (rid, row["applicability_id"])
                require(key not in profiles, "duplicate_profile", key, "duplicate scoped profile")
                profiles[key] = row
            for kind, index, field_name in (("gates", gates, "gate_id"), ("cases", cases, "case_id")):
                for row in tables[kind]:
                    key = row[field_name]
                    require(key not in index, "duplicate_identity", key, "global identity collision")
                    index[key] = (rid, row)
                    require(row["current_result"] == "unassessed" and row["fixture_state"] == "specified-not-materialized"
                            and all(row[x] == "" for x in ("artifact", "tested_commit", "reviewer")),
                            "false_claim", key, "authored record is not an observed/materialized result")
                    require((rid, row["applicability_id"]) in profiles, "profile_reference", key, "profile must belong to this rival")
            for row in tables["sources"]:
                require(row["gate_id"] in rival_gates[rid], "source_gate", rid, "source edge points outside rival")
                require(row["relation"] in {"requirement", "fixture", "baseline-context", "evidence-context", "metric"}, "source_relation", rid, "unknown source relation")
                require(row["covered_clause"] and row["covered_clause"] in row["source_excerpt"], "source_clause", rid, "exact covered clause required")
                require(sha256(row["source_excerpt"].encode("utf-8")) == row["source_sha256"], "source_hash", rid, "preserved source excerpt hash differs")
                sources[(rid, row["source_id"])].append(row)
            represented = {r["source_id"] for r in tables["sources"]} & set(original_ids)
            require(represented == {x for x in original_ids if x.startswith(rid + "-")}, "source_coverage", rid, "original rival source IDs missing or borrowed")
            for row in tables["gates"]:
                gid = row["gate_id"]
                counts[row["gate_kind"]] += 1
                owners[row["primary_owner"]] += 1
                require(row["gate_kind"] in {"implementation", "metric", "scope-resolution"}
                        and row["relevance"] == "required" and row["dispatch_review"] == "pending-L00-L15", "gate_state", gid, "scope/dispatch state changed")
                require(row["primary_owner"] in {f"L{i:02}" for i in range(1, 15)}, "owner", gid, "one accountable delivery lane required")
                if row["gate_kind"] == "scope-resolution":
                    scope_gates.append(gid)
                for field_name in ("gate_dependencies", "metric_gate_ids"):
                    refs = [x for x in row[field_name].split(";") if x and x != "none"]
                    require(all(x in rival_gates[rid] for x in refs), "gate_reference", gid, field_name + " points outside rival")
                for edge in json.loads(row["prerequisites_json"]):
                    require(set(edge) == {"for_state", "branch", "gate_id", "required_state", "case_ids"}, "typed_shape", gid, "typed edge requires five fields")
                    require(edge["for_state"] in {"matched", "exceeded"} and edge["required_state"] in {"matched", "exceeded"}
                            and edge["branch"] in {"always", "ceiling"}, "typed_state", gid, "invalid state/branch")
                    require(edge["gate_id"] in rival_gates[rid] and isinstance(edge["case_ids"], list)
                            and len(edge["case_ids"]) > 0 and len(set(edge["case_ids"])) == len(edge["case_ids"]),
                            "typed_reference", gid, "existing same-rival gate and nonempty unique case subset required")
                    for cid in edge["case_ids"]:
                        require(cid in rival_cases[rid] and cases[cid][1]["gate_id"] == edge["gate_id"],
                                "typed_subset", gid, "prerequisite case must belong to required gate")
                    adjacency[(gid, edge["for_state"])].add((edge["gate_id"], edge["required_state"]))
                    typed_edges += 1
                    typed_memberships += len(edge["case_ids"])
                    branches[edge["branch"]] += 1
            for row in tables["cases"]:
                require(row["gate_id"] in rival_gates[rid], "case_gate", row["case_id"], "case gate must belong to this rival")
                if row["source_case_id"]:
                    require(row["source_case_id"] in rival_cases[rid]
                            and cases[row["source_case_id"]][1]["gate_id"] == row["source_gate_id"],
                            "source_case", row["case_id"], "exact source case/gate binding required")
                elif row["source_gate_id"]:
                    require(row["source_gate_id"] in rival_gates[rid], "source_case", row["case_id"], "unknown source fixture gate")
                if row["gate_id"] in scope_gates:
                    scope_cases.append(row["case_id"])
        # Iterative DFS avoids treating a valid deep state graph as a recursion error.
        done, active = set(), set()
        for start in list(adjacency):
            stack = [(start, False)]
            while stack:
                node, leaving = stack.pop()
                if leaving:
                    active.discard(node)
                    done.add(node)
                elif node in active:
                    require(False, "typed_cycle", node, "cycle in (gate,state) prerequisites")
                    break
                elif node not in done:
                    active.add(node)
                    stack.append((node, True))
                    stack.extend((child, False) for child in adjacency.get(node, ()))
        observed_totals = {"gates": len(gates), "cases": len(cases), "profiles": len(profiles),
                           "source_edges": sum(len(x) for x in sources.values()),
                           "gate_kinds": dict(counts), "typed_edges": typed_edges,
                           "typed_case_memberships": typed_memberships,
                           "original_source_ids": len(original_ids), "scope_cases": len(scope_cases)}
        require(observed_totals == m["expected_totals"], "totals", "manifest", "expected diagnostics disagree with complete membership")
        require(sorted(scope_gates) == m["scope_gate_ids"] and sorted(scope_cases) == m["scope_case_ids"],
                "scope_membership", "manifest", "all existing unresolved scope gates/cohorts required")
        require({x[1] for x in sources} & set(original_ids) == set(original_ids), "source_coverage", "programme", "original source IDs not all represented")
        require({row[1]["gate_id"] for row in cases.values()} == set(gates), "gate_cases", "programme", "every gate requires declared cohorts")
        summary.update(observed_totals)
        summary.update(rivals=len(registry["rivals"]), scoped_sources=len(sources),
                       residual_obligations=len(residual), owners=dict(owners), branches=dict(branches))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, csv.Error) as exc:
        errors.append(error("registry_shape", "programme", exc))
    return {"valid": not errors, "errors": errors, "summary": summary}
