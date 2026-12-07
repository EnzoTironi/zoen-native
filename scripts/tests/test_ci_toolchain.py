"""Exercise the compiler setup used by backend, Expo and local validation."""
import os
from pathlib import Path
import re
import shlex
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
PIN = ROOT / 'scripts/rust-version'
INSTALL = 'scripts/ci-install-rust.sh'


class RustToolchainTests(unittest.TestCase):
    def test_jobs_use_pinned_compiler_with_their_components_and_targets(self):
        version = PIN.read_text().strip()
        self.assertRegex(version, r'^\d+\.\d+\.\d+$')
        with tempfile.TemporaryDirectory() as temp:
            rustup = Path(temp) / 'rustup'
            rustup.write_text('#!/bin/sh\nprintf "%s\\n" "$*"\n')
            rustup.chmod(0o755)
            env = {**os.environ, 'PATH': temp + os.pathsep + os.environ['PATH']}
            jobs = {
                'ci': {'local-integrity': '', 'rust-tests': '--component clippy,rustfmt', 'web-e2e': ''},
                'expo': {
                    'artifact-scope': '', 'client': '',
                    'android-build': '--target aarch64-linux-android,x86_64-linux-android',
                    'release-web-e2e': '--component llvm-tools-preview --target wasm32-unknown-unknown',
                },
            }
            for workflow, expected_jobs in jobs.items():
                source = (ROOT / f'.github/workflows/{workflow}.yml').read_text()
                self.assertNotRegex(source, r'rustup (?:toolchain install|default)\b')
                sections = re.split(r'^  ([\w-]+):\n', source.split('\njobs:\n', 1)[1], flags=re.M)
                for job, body in zip(sections[1::2], sections[2::2]):
                    calls = [shlex.split(line) for line in body.splitlines() if INSTALL in line]
                    if not calls and job not in expected_jobs:
                        continue
                    with self.subTest(workflow=workflow, job=job):
                        options = expected_jobs[job]
                        self.assertEqual(calls, [[f'$GITHUB_WORKSPACE/{INSTALL}', *options.split()]])
                        result = subprocess.check_output(
                            [ROOT / INSTALL, *options.split()], env=env, cwd=ROOT / 'apps/zoen', text=True)
                        install = f'toolchain install {version} --profile minimal {options}'.rstrip()
                        self.assertEqual(result.splitlines(), [install, f'default {version}'])
                self.assertTrue(expected_jobs.keys() <= set(sections[1::2]))

    def test_local_setup_selects_the_same_pin_and_preserves_the_user_default(self):
        with tempfile.TemporaryDirectory() as temp:
            repo = Path(temp)
            subprocess.run(['git', 'init', '-q', temp], check=True)
            (repo / 'scripts').mkdir()
            (repo / 'scripts/rust-version').write_text('2.34.5\n')
            nested = repo / 'apps/zoen'
            nested.mkdir(parents=True)
            for tool in ['rustup', 'cargo']:
                executable = repo / tool
                executable.write_text(f'#!/bin/sh\necho "{tool} $* ($RUSTUP_TOOLCHAIN)" >> "$CALLS"\n')
                executable.chmod(0o755)
            env = {**os.environ, 'HOME': temp, 'PATH': temp + os.pathsep + os.environ['PATH'],
                   'CALLS': str(repo / 'calls')}
            env.pop('RUSTUP_TOOLCHAIN', None)
            for path in ['README.md', 'docs/dev/setup.md']:
                with self.subTest(document=path):
                    doc = (ROOT / path).read_text()
                    block = next(block for block in re.findall(r'```sh\n(.*?)```', doc, re.S)
                                 if 'RUSTUP_TOOLCHAIN=' in block)
                    (repo / 'calls').write_text('')
                    subprocess.run(['sh', '-ec', block], cwd=nested, env=env, check=True)
                    calls = (repo / 'calls').read_text().splitlines()
                    self.assertIn('rustup toolchain install 2.34.5 --profile minimal --component rustfmt,clippy (2.34.5)', calls)
                    self.assertIn('cargo fmt --all --check (2.34.5)', calls)
                    self.assertFalse(any(line.startswith('rustup default ') for line in calls))

    def test_changes_to_installation_inputs_trigger_both_expo_events(self):
        workflow = (ROOT / '.github/workflows/expo.yml').read_text()
        pull_request, push = workflow.split('\n  push:\n', 1)
        for event in [pull_request, push.split('\npermissions:', 1)[0]]:
            for path in ['scripts/rust-version', 'scripts/ci-install-rust.sh']:
                self.assertIn(f"'{path}',", event)

    def test_toolchain_regression_is_run_by_ci(self):
        workflow = (ROOT / '.github/workflows/ci.yml').read_text()
        self.assertIn("python3 -m unittest discover -s scripts/tests -p 'test_ci_toolchain.py' -v", workflow)


if __name__ == '__main__':
    unittest.main()
