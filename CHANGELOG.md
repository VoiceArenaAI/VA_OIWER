# Changelog

All notable changes to this project are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-17

### Added
- Initial release of `va_oiwer`: Orthographically Informed Word Error Rate
  (OIWER) scoring against a reference lattice, with Python normalization
  (indicnlp-based) and a Rust edit-distance core.
- Exact lattice edit distance for phrase slots (slots with multi-word
  variations), so a hypothesis is always scored against its best-matching
  variations.
- Normalization keeps the percent sign `%` as part of the token.
- Support for 24 Indic languages (see README).

[Unreleased]: https://github.com/VoiceArenaAI/VA_OIWER/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/VoiceArenaAI/VA_OIWER/releases/tag/v0.1.0
