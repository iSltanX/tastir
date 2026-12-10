"""Entry point for `python -I oracle` (isolated mode ignores PYTHONPATH, but a directory argument
puts this directory on sys.path). Equivalent to `PYTHONPATH=oracle python -m tastir_oracle`."""
from tastir_oracle.__main__ import main

main()
