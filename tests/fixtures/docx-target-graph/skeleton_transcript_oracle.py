#!/usr/bin/env python3
"""Independent HOUSECAT-DOCX-TARGET-SKELETON transcript oracle.

Builds the frozen version-1 skeleton transcript for the footer paragraph of
`target-graph.docx` from literal inputs in `skeleton-transcript-v1.json`
(paths, raw XML ranges, source text) using only the framing rules of the
proposal. It never calls HouseCat. The resulting stable IDs and digest are
compared with the frozen expectations; the Rust test asserts the engine
produces the same digest.
"""
import hashlib
import json
import pathlib
import sys

HERE = pathlib.Path(__file__).parent


def lp(value: bytes) -> bytes:
    return len(value).to_bytes(8, "big") + value


def u64(value: int) -> bytes:
    return value.to_bytes(8, "big")


def optional(value):
    return b"\x00" if value is None else b"\x01" + lp(value.encode("utf-8"))


def boundary(value):
    return b"\x00" if value is None else b"\x01" + bytes([value[0]]) + lp(value[1].encode())


def sha(data: bytes) -> bytes:
    return hashlib.sha256(data).digest()


def framed_id(domain: bytes, package: bytes, part: str, path: str, prefix: str) -> str:
    return prefix + sha(lp(domain) + u64(1) + lp(package) + lp(part.encode()) + lp(path.encode())).hex()


def framed_payload(domain: bytes, ranges) -> bytes:
    return sha(lp(domain) + u64(1) + b"".join(lp(r) for r in ranges))


def main() -> None:
    case = json.loads((HERE / "skeleton-transcript-v1.json").read_text("utf-8"))
    package = sha((HERE / "target-graph.docx").read_bytes())
    if package.hex() != case["package_sha256"]:
        raise SystemExit(f"package digest changed: {package.hex()}")
    part = case["part_uri"]
    paragraph = case["paragraph_path"]
    run_path = case["run_path"]
    t_path = case["text_path"]
    span_id = f"docx:v1:{package.hex()}:{part}:{t_path}"

    # Accepted source-graph transcript (one TextSlot).
    source_graph = sha(
        lp(b"HOUSECAT-DOCX-SOURCE-GRAPH") + u64(1) + lp(package) + lp(part.encode())
        + lp(paragraph.encode()) + u64(1)
        + b"\x01" + lp(span_id.encode()) + lp(t_path.encode()) + optional(run_path) + optional(None)
        + lp(case["source_text"].encode())
    )
    container_id = framed_id(b"HOUSECAT-DOCX-CONTAINER-ID", package, part, run_path, "docx-container:v1:")
    zone_id = "docx-zone:v1:" + sha(
        lp(b"HOUSECAT-DOCX-MOVEMENT-ZONE") + u64(1) + lp(package) + lp(part.encode())
        + lp(paragraph.encode()) + lp(paragraph.encode()) + boundary(None) + boundary(None)
    ).hex()
    interval_id = "docx-text-interval:v1:" + sha(
        lp(b"HOUSECAT-DOCX-TEXT-INTERVAL-ID") + u64(1) + lp(package) + lp(part.encode())
        + lp(run_path.encode()) + boundary(None) + boundary(None)
    ).hex()
    open_hash = framed_payload(b"HOUSECAT-DOCX-CONTAINER-OPEN", [case["run_open"].encode()])
    close_hash = framed_payload(b"HOUSECAT-DOCX-CONTAINER-CLOSE", [b"", case["run_close"].encode()])
    prefix_hash = framed_payload(b"HOUSECAT-DOCX-CONTAINER-FIXED-PREFIX", [b"", b""])
    shell_hash = framed_payload(b"HOUSECAT-DOCX-TEXT-SHELL", [case["text_open"].encode(), case["text_close"].encode()])
    w_ns = case["word_namespace"]

    transcript = b"".join([
        lp(b"HOUSECAT-DOCX-TARGET-SKELETON"), u64(1), lp(package), lp(source_graph),
        lp(part.encode()), lp(paragraph.encode()),
        # containers
        u64(1),
        lp(container_id.encode()), lp(run_path.encode()), bytes([2]), bytes([1]), optional(None),
        bytes([1]), optional(None), lp(zone_id.encode()), lp(open_hash), lp(close_hash), lp(prefix_hash),
        u64(1), bytes([2]), optional("w"), lp(w_ns.encode()), bytes([1]), optional(None),
        # text templates
        u64(1), lp(span_id.encode()), lp(container_id.encode()), lp(shell_hash), lp(case["source_text"].encode()),
        # text intervals
        u64(1), lp(interval_id.encode()), lp(container_id.encode()), lp(zone_id.encode()),
        boundary(None), boundary(None), u64(1), lp(span_id.encode()),
        # opaque codes, anchors, fixed occurrences
        u64(0), u64(0), u64(0),
        # movement zones
        u64(1), lp(zone_id.encode()), bytes([1]), optional(None), boundary(None), boundary(None),
        # source tree
        u64(1), bytes([1]), lp(container_id.encode()), u64(1), bytes([2]), lp(span_id.encode()),
        # capability Editable
        bytes([1]),
    ])
    digest = sha(transcript).hex()
    actual = {
        "source_graph_sha256": source_graph.hex(),
        "container_id": container_id,
        "movement_zone_id": zone_id,
        "interval_id": interval_id,
        "expected_target_skeleton_sha256": digest,
    }
    for key, value in actual.items():
        expected = case[key]
        if not isinstance(expected, str) or len(expected) < 64:
            raise SystemExit(f"{key} must be frozen in the JSON vector")
        if expected != value:
            raise SystemExit(f"{key} mismatch: expected {expected}, got {value}")
    print(digest)


if __name__ == "__main__":
    try:
        main()
    except SystemExit as error:
        if error.code not in (None, 0):
            print(error, file=sys.stderr)
            sys.exit(1)
