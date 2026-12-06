# Architecture governance

The [source map](architecture-governance-map.md) traces product ownership. This log tracks migrations from main at `346af1f71`. A batch records the old callers, the chosen owner and the evidence for preserving their contract.

| Area | Migration and decision | Evidence |
| --- | --- | --- |
| Maintained Git blobs | The installed hook owns eligibility and size classification. The index audit and staged-change check still choose their own candidate sets. Installing a hook copies a single executable. | `8908e011b`. The 45 Git hook tests passed. Before and after, the baseline index report was byte-identical with 5,115 candidates and 23 existing violations. |
| Binary document tools | The binary tool module owns the stable alias encoding. The DeckCraft public entry keeps its smaller namespace. Stored aliases remain readable with the same hash, bounds and case rules. | `1580e9fd8`. The five-format fixture passed against both implementations. All 63 unit and seven integration tests in the miniapps crate passed after migration. |
| Native build inputs | The Expo artifact module owns the five Android tooling inputs used by the source stamp and both guarded build paths. The Python provenance record and workflow filters have different scopes. | `ed323367d`, `edaffae15`. Editing the callback patch invalidated the stamp and reached Cargo qualification. Seventeen proxy and orchestration tests passed. Three opt-in NDK cases were skipped. |
| Workspace crate paths | The workspace manifest locates internal dependencies. Member manifests retain their own features and dependency kinds. Mini-app build templates that target separately assembled engine workspaces retain their relative paths. | `8ca022b46`. Locked Cargo metadata was byte-identical for the 26 workspace members and 745 resolved packages. |

## Work queue

| Subject | Next decision or verification |
| --- | --- |
| Home actions | Exercise the native menu using the existing shared action catalog, including Details and independent pin controls. |
| Scene codec | Break the runtime import cycle between scene host and codec and compare platform dependency graphs and generated editor assets. |
| Web media | Verify whether media and profile drivers can share object URL ownership while keeping independent disposal. |
| JSON serialization | Trace callers outside DeckCraft to determine who owns the canonical byte representation. |
| Rust compiler | Inventory the CI environments, documented setup, container images and upstream engine pins before consolidating the version used for workspace validation. |
| File size | Classify pre-existing violations by ownership and real change boundaries. An unchanged baseline does not qualify a new oversized file. |
| Native and browser repair | Preserve negotiated read and cursor recovery behavior. A shared implementation requires matching protocol vectors across clients. |
| Similar code in separate engines | Distinguish upstream-maintained files, assembled engine templates and copied host logic using the source and the build recipes. |

Local unit or source checks qualify the recorded boundary. Device acceptance and service journeys have their own requirements in the [setup guide](setup.md) and [acceptance manifest](../../apps/zoen/acceptance.json).
