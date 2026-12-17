# va_oiwer

A fast scorer for **OIWER** (Orthographically Informed Word Error Rate), an
orthography-aware alternative to plain WER for Indic-language ASR.

Instead of penalizing legitimate spelling and transliteration variants, OIWER
scores a hypothesis against a **lattice** of accepted reference variations per
word/phrase, so valid orthographic variants aren't counted as errors.

Normalization runs in Python (indicnlp-based); the edit-distance alignment over
the lattice is implemented in Rust for speed.

## Install

```bash
pip install va_oiwer
```

Works on **CPython 3.8+** (Linux, macOS, Windows). Prebuilt wheels — no Rust
toolchain needed.

## Usage

```python
from va_oiwer import oiwer

score, final_h, final_r, final_ops, (ins, dele, sub), \
    total_ref_words, metadata, std_refs = oiwer(
        hypothesis="नमस्ते दुनिया",
        reference_lists=[["नमस्ते"], ["दुनिया", "विश्व"]],   # lattice: variations per slot
        input_language="hindi",
    )
print(score)   # OIWER, as a percentage
```

### Arguments

| arg | type | description |
|---|---|---|
| `hypothesis` | `str` | the ASR output text |
| `reference_lists` | `list[list[str]]` | the reference lattice — one list of accepted variations per slot (a variation may span multiple words) |
| `input_language` | `str` | a language name, e.g. `"hindi"`, `"tamil"`, `"urdu"` (see list below) |

### Returns

A tuple:

```
(oiwer_score,                    # float — error percentage
 final_h,                        # list[str] — aligned hypothesis words
 final_r,                        # list[str] — aligned reference words (" " = insertion)
 final_ops,                      # list[str] — per slot: 'c' correct, 's' sub, 'd' del, 'i' ins
 (insertions, deletions, substitutions),
 total_reference_words,          # int
 final_metadata,                 # list — [lat_idx, var_idx, word_idx] per reference word (None for insertions)
 standardized_reference_lists)   # list[list[str]] — the normalized lattice used internally
```

### Supported languages

`assamese`, `bengali`, `bodo`, `dogri`, `gujarati`, `hindi`, `kannada`,
`kashmiri`, `konkani`, `maithili`, `malayalam`, `manipuri`, `marathi`,
`nepali`, `odia`, `punjabi`, `sanskrit`, `santali`, `sindhi`, `tamil`,
`telugu`, `urdu`, `chattisgarhi`, `bhojpuri`.

## How it works

Scoring runs in two stages. First, text normalization (indicnlp-based) runs in
Python — script-specific character handling, punctuation stripping, and Unicode
normalization. Then the edit-distance alignment over the reference lattice runs
in a compiled Rust core, which is where the speedup comes from. The normalized
lattice used internally is returned as `standardized_reference_lists` so results
are inspectable.


## Development

The Rust core is built with [maturin](https://github.com/PyO3/maturin):

```bash
pip install maturin
maturin develop --release   # compile the Rust core into your active venv
pytest -q                   # run the test suite
```

## Citation

OIWER was introduced in:

```bibtex
@misc{bhogale2026orthographicallyinformedevaluationspeechrecognition,
      title={Towards Orthographically-Informed Evaluation of Speech Recognition Systems for Indian Languages}, 
      author={Kaushal Santosh Bhogale and Tahir Javed and Greeshma Susan John and Dhruv Rathi and Akshayasree Padmanaban and Niharika Parasa and Mitesh M. Khapra},
      year={2026},
      eprint={2603.00941},
      archivePrefix={arXiv},
      primaryClass={cs.CL},
      url={https://arxiv.org/abs/2603.00941}, 
}
```

## License

MIT © [VoiceArenaAI](https://github.com/VoiceArenaAI/VA_OIWER)