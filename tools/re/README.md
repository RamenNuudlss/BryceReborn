# Reverse-engineering harness (local use only)

These scripts run routines from the user's own `Bryce 3D.exe` inside the Unicorn CPU emulator
to get ground-truth values, then check independent models (`nmodel.py`) against them. Nothing
from the original binaries is stored in this repository; tables are read at runtime.

- `emu.py`: loads the executable image, stubs msvcrt `_ftol`, runs the table initialiser,
  calls functions with a fixed stub (Unicorn caches translated code, so never rewrite it).
- `nmodel.py`: Python models of the noise types and octave accumulators.
- `vtest.py`: random-sample comparison of a model against the original routine.
- `bdis.py`: Capstone disassembly helper.

Requires: `pip install unicorn capstone keystone-engine pefile`.
