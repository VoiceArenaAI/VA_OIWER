"""va_oiwer -- Open-lattice Indic Word Error Rate (OIWER).

Normalization runs in Python (indicnlp); the DP alignment core is a Rust
extension (``va_oiwer._oiwer_core``). The public ``oiwer()`` returns an
8-tuple (see its docstring).
"""
from ._normalize import (
    lang_codes,
    clean_lattice,
    refine_sentence,
    normalize_sentence,
    standardize_hypothesis,
    standardize_reference_lists,
)
from ._oiwer_core import compute as _compute

try:
    from importlib.metadata import version as _pkg_version

    __version__ = _pkg_version("va_oiwer")
except Exception:  # pragma: no cover - not installed as a distribution
    __version__ = "0.0.0"

__all__ = [
    "oiwer",
    "lang_codes",
    "clean_lattice",
    "refine_sentence",
    "normalize_sentence",
]


def oiwer(hypothesis, reference_lists, input_language):
    """Compute the OIWER score and alignment for a hypothesis against a
    reference lattice.

    Parameters
    ----------
    hypothesis : str
        The ASR hypothesis text.
    reference_lists : list[list[str]]
        The reference lattice: one list of accepted variations per slot.
    input_language : str
        A language name present in :data:`lang_codes` (e.g. ``"hindi"``).

    Returns
    -------
    tuple
        ``(oiwer_score, final_h, final_r, final_ops, (ins, del, sub),
        total_reference_words, final_metadata, standardized_reference_lists)``
    """
    iso_code = lang_codes[input_language]

    hyp_words = standardize_hypothesis(hypothesis, iso_code)
    std_refs = standardize_reference_lists(reference_lists, iso_code)

    (
        oiwer_score,
        final_h,
        final_r,
        final_ops,
        counts,
        total_reference_words,
        final_metadata,
    ) = _compute(hyp_words, std_refs)

    return (
        oiwer_score,
        final_h,
        final_r,
        final_ops,
        tuple(counts),
        total_reference_words,
        final_metadata,
        std_refs,
    )
