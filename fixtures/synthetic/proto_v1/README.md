# Synthetic protocol fixtures

These files are protocol-shaped frames produced by the repository's own generator.
They exist to make parser regression tests deterministic and reviewable.

They are **not** real-platform captures, have not been sanitized from production
traffic, and do not establish live protocol compatibility. A real sanitized frame
set remains blocked until testing is performed in an owned or explicitly authorized
live room and the collection is reviewed for secrets and personal data.
