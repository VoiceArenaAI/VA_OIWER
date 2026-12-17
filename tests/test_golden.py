"""Self-contained golden test — runs in CI without any external corpus.

Values in golden_cases.json were frozen from the verified implementation
(which matched the original pure-Python reference bit-for-bit across all
14,714 lattices in 15 languages). Any drift here means the DP/normalization
behaviour changed.
"""
import json
import os

import pytest

from va_oiwer import oiwer

HERE = os.path.dirname(os.path.abspath(__file__))
with open(os.path.join(HERE, "golden_cases.json"), encoding="utf-8") as _f:
    GOLDEN = json.load(_f)


@pytest.mark.parametrize("case", GOLDEN, ids=[c["language"] + ":" + (c["hypothesis"][:12] or "<empty>") for c in GOLDEN])
def test_golden(case):
    score, fh, fr, fops, counts, total, meta, std = oiwer(
        case["hypothesis"], case["reference_lists"], case["language"]
    )
    exp = case["expected"]
    assert abs(score - exp["score"]) < 1e-9
    assert fh == exp["final_h"]
    assert fr == exp["final_r"]
    assert fops == exp["final_ops"]
    assert list(counts) == exp["counts"]
    assert total == exp["total_reference_words"]
    assert meta == exp["final_metadata"]
    assert std == exp["standardized_reference_lists"]


def test_smoke():
    score, *_ = oiwer("नमस्ते दुनिया", [["नमस्ते"], ["दुनिया", "विश्व"]], "hindi")
    assert score == 0.0
