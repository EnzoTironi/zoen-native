"""Keep local crate locations in the root Cargo workspace dependency table."""
import json
from pathlib import Path
import subprocess
import unittest

try:
    import tomllib
except ModuleNotFoundError:
    import tomli as tomllib  # scripts/requirements-python.txt on Python < 3.11

ROOT = Path(__file__).resolve().parents[2]


class WorkspaceDependencyTests(unittest.TestCase):
    def test_members_inherit_internal_dependency_paths(self):
        metadata = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--locked", "--offline", "--no-deps", "--format-version", "1"],
            cwd=ROOT,
        ))
        members = set(metadata["workspace_members"])
        manifests = [Path(pkg["manifest_path"]) for pkg in metadata["packages"] if pkg["id"] in members]
        directories = {manifest.parent for manifest in manifests}
        for manifest in manifests:
            with manifest.open("rb") as stream:
                package = tomllib.load(stream)
            # A dev-dependency on "." enables this crate's own test features
            # without duplicating another member's location.
            other_members = directories - {manifest.parent}
            for table in [package, *package.get("target", {}).values()]:
                for kind in ("dependencies", "build-dependencies", "dev-dependencies"):
                    for name, dependency in table.get(kind, {}).items():
                        if isinstance(dependency, dict) and "path" in dependency:
                            path = (manifest.parent / dependency["path"]).resolve()
                            if path in other_members:
                                self.fail(f"{manifest.relative_to(ROOT)}: inherit {name} from workspace.dependencies")
