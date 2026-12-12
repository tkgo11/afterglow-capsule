"""Track resources created by the offline gate tests for the final suite check."""
from pathlib import Path

TEMP_DIRS = []
CHILDREN = []


def track_temp(directory):
    TEMP_DIRS.append(Path(directory.name))
    return directory
