"""Real immutable Git histories exercise the frontend-only Rust CI boundary."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import unittest

from ci_frontend_scope_fixture import (
    BUNDLE_MANIFESTS, FRONTEND, SCOPE, SOURCE, FrontendRepositoryFixture,
)


class FrontendScopeTests(FrontendRepositoryFixture):
    def test_verified_frontend_and_app_tests_skip_only_rust(self):
        self.edit_frontend()
        self.write("apps/zoen/src/core/scope-fixture.test.ts", "export const contract = 'UI';\n")
        result = self.classify()
        self.assertTrue(result["frontend_only"], result)
        self.assertFalse(result["documentation_only"], result)
        self.assertFalse(result["run_rust"], result)

    def test_mixed_native_generated_config_and_unknown_inputs_keep_rust(self):
        for path in ("Cargo.toml", "Cargo.lock", "scripts/rust-version", "scripts/ci-install-rust.sh", "crates/fixture/src/lib.rs", "build.rs",
                     "scripts/dev.mjs", ".github/workflows/ci.yml", "devtools/input.ts",
                     "apps/zoen/app.config.ts", "apps/zoen/package.json", "apps/zoen/tsconfig.json",
                     "apps/zoen/modules/native.swift", "apps/zoen/src/core/generated/Command.ts",
                     "apps/zoen/src/miniapps/vendor/resource.ts", "apps/zoen/src/core/types.ts",
                     "apps/zoen/src/core/driver.ts", "apps/zoen/src/media/native-media.ts",
                     "apps/zoen/src/media/driver.ios.ts", "apps/zoen/src/schema.d.ts",
                     "apps/zoen/src/contract.json", "packages/zoen-miniapp-sdk/src/shared.ts",
                     "apps/zoen/src/app/template.html", "README.md"):
            with self.subTest(path=path):
                self.git("reset", "--hard", self.base)
                self.git("clean", "-fdq")
                self.edit_frontend()
                self.write(path, "Changed input\n")
                self.assert_full(self.classify())

    def test_push_unknown_empty_and_invalid_revisions_never_skip(self):
        self.assert_full(self.classify(self.base))
        self.edit_frontend()
        head = self.commit()
        for event in ("push", "workflow_dispatch", "pull_request_target", ""):
            self.assert_full(self.classify(head, event))
        for base, target in (("0" * 40, head), (self.base, "0" * 40)):
            self.assert_full(SCOPE.classify(base, target, "pull_request"))

    def test_rename_delete_symlink_and_mode_changes_never_skip(self):
        for operation in ("rename", "delete", "symlink", "executable"):
            with self.subTest(operation=operation):
                self.git("reset", "--hard", self.base)
                self.git("clean", "-fdq")
                if operation == "rename":
                    self.git("mv", FRONTEND, "apps/zoen/src/app/renamed.tsx")
                elif operation == "delete":
                    Path(FRONTEND).unlink()
                elif operation == "symlink":
                    Path(FRONTEND).unlink()
                    Path(FRONTEND).symlink_to("../../../../outside")
                else:
                    self.edit_frontend()
                    Path(FRONTEND).chmod(0o755)
                self.assert_full(self.classify())

    def test_binary_or_empty_typescript_is_not_a_verified_frontend_input(self):
        for value in (b"\0binary", b"\xff", b""):
            self.write(FRONTEND, value)
            self.assert_full(self.classify())

    def test_direct_or_shared_json_consumers_keep_the_full_lane(self):
        for consumer, body in (
            ("crates/fixture/src/lib.rs", f'const INPUT: &str = include_str!("../../../{FRONTEND}");\n'),
            ("crates/fixture/src/lib.rs", 'fn input() { let _ = "scope-fixture.tsx"; }\n'),
            ("contracts/shared.json", json.dumps({"inputs": [FRONTEND]})),
            ("tools/read-frontend.py", f'INPUT = "{FRONTEND}"\n'),
            ("crates/fixture/src/lib.rs", 'fn dynamic_input() { let _ = "apps/zoen/src"; }\n'),
            ("crates/fixture/src/lib.rs", 'fn dynamic_input() { let _ = ["apps", "zoen", "src"]; }\n'),
        ):
            with self.subTest(consumer=consumer, body=body):
                self.git("reset", "--hard", self.base)
                self.git("clean", "-fdq")
                original = self.base
                self.write(consumer, body)
                base = self.commit()
                self.edit_frontend()
                self.assert_full(self.classify(base=base))
                self.base = original

    def test_unrelated_filename_suffix_is_not_a_dependency(self):
        self.write("contracts/unrelated.json", '{"source":"durable-scope-fixture.tsx"}')
        self.base = self.commit()
        self.edit_frontend()
        result = self.classify()
        self.assertTrue(result["frontend_only"], result)

    def test_actual_manifest_declared_transitive_frontend_input_keeps_rust(self):
        original = json.loads(Path(BUNDLE_MANIFESTS[0]).read_text())
        self.assertTrue(original["sources"], "Exercise the actual compiled source manifest")
        self.assertEqual(original["resourceUri"], "ui://zoen/deckcraft/index.html")
        original["sources"][FRONTEND] = hashlib.sha256(Path(FRONTEND).read_bytes()).hexdigest()
        self.pin_manifest(original)
        self.edit_frontend()
        result = self.classify()
        self.assert_full(result)
        self.assertIn("embedded-resource", result["reason"])

    def test_nested_provenance_input_is_also_part_of_the_closure(self):
        data = json.loads(Path(BUNDLE_MANIFESTS[0]).read_text())
        data["provenance"] = {"compiled": [{"source": FRONTEND}]}
        self.pin_manifest(data)
        self.edit_frontend()
        self.assert_full(self.classify())

    def test_word_bootstrap_declared_frontend_input_keeps_rust(self):
        path = "crates/miniapps/resources/generated/wordcraft-bootstrap.manifest.json"
        self.assertIn(path, SCOPE.SOURCE_BUNDLE_MANIFESTS)
        data = json.loads(Path(path).read_text())
        self.assertEqual(data["resourceUri"], "ui://zoen/wordcraft/index.html")
        self.assertTrue(data["sources"])
        data["sources"][FRONTEND] = hashlib.sha256(Path(FRONTEND).read_bytes()).hexdigest()
        self.pin_manifest(data, path)
        self.edit_frontend()
        result = self.classify()
        self.assert_full(result)
        self.assertIn("embedded-resource", result["reason"])

    def test_word_bootstrap_empty_source_closure_never_skips_rust(self):
        path = "crates/miniapps/resources/generated/wordcraft-bootstrap.manifest.json"
        self.pin_manifest({"sources": {}}, path)
        self.edit_frontend()
        result = self.classify()
        self.assert_full(result)
        self.assertIn("Invalid bundled source closure", result["reason"])

    def test_manifest_parse_shape_and_hash_failures_default_full(self):
        original = self.base
        for data in (b"not JSON", b"[]", b'{"sources":{}}', b'{"sources":{"x":42}}'):
            self.git("reset", "--hard", original)
            path = BUNDLE_MANIFESTS[0]
            self.write(path, data)
            SCOPE.FRONTEND_CONTRACTS[path] = hashlib.sha256(data).hexdigest()
            self.base = self.commit()
            self.edit_frontend()
            self.assert_full(self.classify())

    def test_unknown_manifest_or_incomplete_profile_stays_full(self):
        self.write("crates/miniapps/resources/new.manifest.json", '{"sources":{}}')
        self.base = self.commit()
        self.edit_frontend()
        result = self.classify()
        self.assert_full(result)
        self.assertIn("Unknown or missing", result["reason"])
        self.git("reset", "--hard", self.base)
        SCOPE.FRONTEND_CONTRACTS.pop(SCOPE.RESOURCE_MANIFESTS[0])
        self.edit_frontend()
        self.assert_full(self.classify())

    def test_pinned_blob_framing_and_missing_or_nonblob_inputs(self):
        path = "contracts/fixture.bin"
        body = b"line one\nline two\x00last byte"
        SCOPE.FRONTEND_CONTRACTS[path] = hashlib.sha256(body).hexdigest()
        self.write(path, body)
        original = self.commit()
        self.edit_frontend()
        self.assertTrue(self.classify(base=original)["frontend_only"])
        for directory in (False, True):
            with self.subTest(directory=directory):
                self.git("reset", "--hard", original)
                Path(path).unlink()
                if directory:
                    self.write(path + "/leaf", body)
                base = self.commit()
                self.edit_frontend()
                self.assert_full(self.classify(base=base))

    def test_contract_drift_in_either_endpoint_stays_full(self):
        for path in self.pins:
            with self.subTest(path=path):
                self.git("reset", "--hard", self.base)
                self.git("clean", "-fdq")
                self.write(path, Path(path).read_bytes() + b"\n# drift\n")
                base = self.commit()
                self.edit_frontend()
                result = self.classify(base=base)
                self.assert_full(result)
                self.assertIn("contract drift", result["reason"])
                # Restoring the head still cannot hide the base contract change.
                self.write(path, (SOURCE.parents[1] / path).read_bytes())
                self.assert_full(self.classify(base=base))

    def test_stale_side_branch_or_ambiguous_merge_bases_keep_rust(self):
        self.git("checkout", "-qb", "frontend")
        self.edit_frontend()
        head = self.commit()
        self.git("checkout", "-qb", "base", self.base)
        self.write("crates/fixture/src/lib.rs", "pub fn new_consumer() {}\n")
        base = self.commit()
        self.assert_full(self.classify(head, base=base))
        tree = self.git("rev-parse", self.base + "^{tree}")
        first = self.git("commit-tree", tree, "-p", self.base, "-m", "first")
        second = self.git("commit-tree", tree, "-p", self.base, "-m", "second")
        left = self.git("commit-tree", tree, "-p", first, "-p", second, "-m", "left")
        right = self.git("commit-tree", tree, "-p", second, "-p", first, "-m", "right")
        self.assert_full(self.classify(right, base=left))

    def candidate(self, base, head):
        self.git("checkout", "-q", base)
        self.git("merge", "--no-ff", "--no-edit", head)
        return self.git("rev-parse", "HEAD")

    def test_canonical_tested_merge_admits_stale_frontend_without_skipping_contracts(self):
        self.edit_frontend()
        head = self.commit()
        self.git("checkout", "-q", self.base)
        self.write("crates/fixture/src/lib.rs", "pub fn already_on_base() {}\n")
        base = self.commit()
        candidate = self.candidate(base, head)
        self.assert_full(SCOPE.classify(base, head, "pull_request"))
        result = SCOPE.classify(base, head, "pull_request", candidate)
        self.assertTrue(result["frontend_only"], result)
        self.assertEqual(result["paths"], [FRONTEND])
        # A new base-side reader changes the actual integration boundary even
        # though the branch itself still contains only the frontend edit.
        self.git("checkout", "-q", base)
        self.write("contracts/reader.json", json.dumps({"input": FRONTEND}))
        reading_base = self.commit()
        reading_candidate = self.candidate(reading_base, head)
        self.assert_full(SCOPE.classify(reading_base, head, "pull_request", reading_candidate))

    def test_candidate_parent_tree_checkout_and_conflict_uncertainty_stay_full(self):
        self.edit_frontend()
        head = self.commit()
        self.git("checkout", "-q", self.base)
        self.write("unrelated.txt", "base\n")
        base = self.commit()
        candidate = self.candidate(base, head)
        tree = self.git("rev-parse", base + "^{tree}")
        forged = self.git("commit-tree", tree, "-p", base, "-p", head, "-m", "forged")
        self.assert_full(SCOPE.classify(base, head, "pull_request", "0" * 40))
        self.assert_full(SCOPE.classify(base, head, "pull_request", head))
        self.git("checkout", "-q", forged)
        self.assert_full(SCOPE.classify(base, head, "pull_request", forged))
        self.assert_full(SCOPE.classify(base, head, "pull_request", candidate))
        self.git("checkout", "-q", base)
        self.write(FRONTEND, "conflicting base body\n")
        conflict_base = self.commit()
        false_merge = self.git("commit-tree", tree, "-p", conflict_base, "-p", head, "-m", "conflict")
        self.git("checkout", "-q", false_merge)
        self.assert_full(SCOPE.classify(conflict_base, head, "pull_request", false_merge))

    def test_canonical_merge_mixed_rust_or_native_input_remains_full(self):
        for path in ("crates/fixture/src/lib.rs", "apps/zoen/src/core/types.ts",
                     "apps/zoen/modules/native.swift", "apps/zoen/src/core/generated/Command.ts"):
            self.git("checkout", "-q", self.base)
            self.edit_frontend()
            self.write(path, "changed contract\n")
            head = self.commit()
            self.git("checkout", "-q", self.base)
            self.write("unrelated.txt", "base\n")
            base = self.commit()
            candidate = self.candidate(base, head)
            self.assert_full(SCOPE.classify(base, head, "pull_request", candidate))

    def test_json_and_github_outputs_only_skip_after_positive_classification(self):
        self.edit_frontend()
        head = self.commit()
        output, summary = Path(".git/output"), Path(".git/summary")
        env = {**self.env, "GITHUB_OUTPUT": str(output), "GITHUB_STEP_SUMMARY": str(summary)}
        run = subprocess.run([sys.executable, str(SOURCE), "--base", self.base, "--head", head,
                              "--event", "pull_request"], env=env, capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        result = json.loads(run.stdout)
        self.assertFalse(result["run_rust"], result)
        self.assertIn("run_rust=false", output.read_text())
        self.assertIn("frontend_only=true", output.read_text())
        self.assertIn("Rust job SKIPPED: no application Rust compilation or journeys", summary.read_text())
        run = subprocess.run([sys.executable, str(SOURCE), "--base", "missing", "--head", head,
                              "--event", "pull_request"], env=env, capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertTrue(json.loads(run.stdout)["run_rust"])
        self.assertTrue(output.read_text().endswith("run_rust=true\n"))

    def test_workflow_keeps_guards_client_scope_and_full_failure_fallback(self):
        workflow = (SOURCE.parents[1] / ".github/workflows/ci.yml").read_text()
        rust = re.search(r"(?ms)^  rust:\n(.*?)(?=^  [a-z]|\Z)", workflow)[1]
        shards = re.search(r"(?ms)^  rust-tests:\n(.*?)(?=^  [a-z]|\Z)", workflow)[1]
        local = re.search(r"(?ms)^  local-integrity:\n(.*?)(?=^  [a-z]|\Z)", workflow)[1]
        self.assertIn("!cancelled()", shards)
        self.assertIn("needs.change-scope.result != 'success' ||", shards)
        self.assertIn("needs.change-scope.outputs.run_rust != 'false'", shards)
        self.assertIn("always()", rust)
        self.assertIn("needs.change-scope.result != 'success' ||", rust)
        self.assertIn("needs.change-scope.outputs.run_rust != 'false'", rust)
        for guard in ("Shared Cargo source qualification guard", "Observed UI action choice guard",
                      "Expo Core shared-target entrypoint contracts"):
            self.assertIn(guard, local)
            self.assertNotIn(guard, rust)
        self.assertIn("timeout-minutes: 60", shards)
        self.assertIn("cargo test --workspace --exclude zoen-cli --no-fail-fast", shards)
        self.assertIn("python3 scripts/ci-rust-shards.py 0", shards)
        self.assertIn("python3 scripts/ci-rust-shards.py 1", shards)
        self.assertIn("python3 scripts/ci-rust-shards.py 2", shards)
        self.assertIn("cargo clippy --workspace --all-targets -- -D warnings", shards)
        self.assertIn("fail-fast: false", shards)
        self.assertIn('run: ${{ matrix.command }}', shards)
        self.assertIn('needs: [change-scope, rust-tests, photo-helper]', rust)
        self.assertIn('test "$RUST_RESULT" = success', rust)
        gate = '\n'.join(line[10:] for line in rust.split('        run: |\n', 1)[1].splitlines() if line.startswith('          '))
        for result in ("success", "failure", "cancelled", "skipped", ""):
            run = subprocess.run(['sh', '-c', gate],
                                 env={**self.env, "RUST_RESULT": result, "PHOTO_ONLY": "false", "RUN_PHOTO": "false"})
            self.assertEqual(run.returncode == 0, result == "success")
        self.assertNotIn("frontend_only", workflow[workflow.index("  web-e2e:"):])
        self.assertIn("documentation_only != 'true'", workflow[workflow.index("  web-e2e:"):])


if __name__ == "__main__":
    unittest.main()
