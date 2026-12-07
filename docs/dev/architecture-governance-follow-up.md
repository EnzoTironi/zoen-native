# Follow-up architecture review

The second pass covered the [same twelve areas and state owners](architecture-governance-map.md). It compared the integrated branch against main at `346af1f71` and used `abb8abfc8` to distinguish follow-up changes from the first review.

| Change | Evidence for the decision |
| --- | --- |
| Capture the web voice destination, reply/thread and waveform before reading the blob. | A delayed-read test changed the caller's destination and levels during the read. The old driver sent the clip to the changed destination. The fixed driver retained the original. |
| Resolve Expo public overrides in one place for the manifest and runtime. | Production Metro bundles for iOS, Android and web resolved the same overrides. Expo reads each public variable through a literal property so Metro can inline it. |
| Keep localized signed tool presentation with approvals. | Across five feature families, 118 tests passed before and after. A comparison of 180 outputs covered 29 tools and an unknown tool, both languages and missing or malformed arguments. |
| Trigger Expo checks when their script inputs change and verify immutable contract blobs once per tree. | Seven previously unwatched scripts each selected the expected jobs in push and pull-request scenarios. A digest mismatch or a missing contract continues to select the conservative path. |
| Share the four capture commitment refinements across native writes and continuity checks. | Five historical hash vectors cover association, two ordered tool decisions, publication and receipt. The continuity cycle shrank from five modules to three. The three policy recovery cuts exercised PostgreSQL dump/restore, revocation and stale evidence. |
| Release the completed async phase before creating the next recovery fixture. | With the default test stack, the old suite aborted during a database connection. The revised runner completed exactly the same 52 named scenarios as the enlarged-stack baseline, including the concurrent claim and 16 MiB capture. An earlier loaded run hit an FDB transaction timeout. The complete retry passed with the original transaction limits. |
| Publish the dependency graph extractors with the source map. | The collector inventories its own evidence tools separately. A clean Git object database can supply source for both revisions. The graph guide documents how computed imports and text matches limit the analysis. |

## Integration evidence

The release build of the Android app completed its Gradle assembly and all 28 JVM tests. The client suite passed all 3,635 checks with Xcode selected. The native core passed all 1,455 tests.

The Linux ARM64 fork test exercised retirement, generation and writer locks on a real subprocess before exec. The VM did not expose KVM for Firecracker. The web release completed all 29 steps in English and all 29 in Brazilian Portuguese with a local Rust relay, PostgreSQL, FoundationDB and a native CLI peer. The release verified the worker and WASM, encrypted device linking, attachments, drawing edits, cold reload and local erasure.

Expo Doctor 1.21.5 produced byte-identical reports for clean snapshots of main and the branch. Nineteen of twenty checks passed. Its recommendation to align 34 package versions is a separate SDK upgrade.

The [pull request](https://github.com/EnzoTironi/zoen-native/pull/929) records the local native qualification and hosted Actions status. The editor bootstrap promotion still requires the operator manifests and sealed artifacts listed in the [work queue](architecture-governance-progress.md#work-queue).
