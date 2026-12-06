# Architecture governance

The [source map](architecture-governance-map.md) traces product ownership. This log tracks migrations from main at `346af1f71`. A batch records the old callers, the chosen owner and the evidence for preserving their contract.

| Area | Migration and decision | Evidence |
| --- | --- | --- |
| Maintained Git blobs | The installed hook owns eligibility and size classification. The index audit and staged-change check still choose their own candidate sets. Installing a hook copies a single executable. | `8908e011b`. The 45 Git hook tests passed. Before and after, the baseline index report was byte-identical with 5,115 candidates and 23 existing violations. |
| Binary document tools | The binary tool module owns the stable alias encoding. The DeckCraft public entry keeps its smaller namespace. Stored aliases remain readable with the same hash, bounds and case rules. | `1580e9fd8`. The five-format fixture passed against both implementations. All 63 unit and seven integration tests in the miniapps crate passed after migration. |
| Native build inputs | The Expo artifact module owns the five Android tooling inputs used by the source stamp and both guarded build paths. The Python provenance record and workflow filters have different scopes. | `ed323367d`, `edaffae15`. Editing the callback patch invalidated the stamp and reached Cargo qualification. Seventeen proxy and orchestration tests passed. Three opt-in NDK cases were skipped. |
| Workspace crate paths | The workspace manifest locates internal dependencies. Member manifests retain their own features and dependency kinds. Mini-app build templates that target separately assembled engine workspaces retain their relative paths. | `8ca022b46`. Locked Cargo metadata was byte-identical for the 26 workspace members and 745 resolved packages. |
| Home card actions | All three platforms obtain the full action menu from the shared catalog. iOS retains its native buttons and SF Symbols. | `4e8ad80a7`. Compared labels, symbols and callbacks for 512 combinations. Typecheck, lint, formatting and 12 focused tests passed. |
| Browser preview URLs | Each media or profile driver owns a separate collection of object URLs. Creation, revocation and disposal now use one implementation. | `7f7bd97e3`. Thirteen tests cover release, repeated disposal and simultaneous hosts. |
| Wrangler acceptance | Header checks, hosting checks and E2E journeys allocate their port pair through the web process module. The child still binds after selection. | `c885e73cc`. All three original allocators released both sockets. With the shared allocator, both sockets could be rebound in each of 25 independently reviewed trials. |
| Scene host and codec | The codec owns byte bounds and uses the Rust-generated DTO. The host continues exporting the public types and constants. | `8d7055d82`. Metro resolved the codec independently for iOS, Android and web. The standalone-bundle regression failed before the edit. All 41 focused tests passed after it. |

## Work queue

| Subject | Next decision or verification |
| --- | --- |
| Release bootstrap promotion | The five locally rebuilt editor bootstraps each grew four bytes after the codec migration. DeckCraft's official `--check` already failed against the original tracked vendor artifact. Rebuilding in isolation changed its hash from `21b9eb78…` before to `e91ecf35…` after. Promotion requires matching operator manifests and qualification of sealed JS/WASM resources. Existing published bytes were retained. |
| JSON serialization | Trace callers outside DeckCraft to determine who owns the canonical byte representation. |
| Rust compiler | Inventory the CI environments, documented setup, container images and upstream engine pins before consolidating the version used for workspace validation. |
| File size | Of the 23 original violations, seven are files in the historical Telegram matrix, nine are other documentation or research records, four are upstream engine patches, one is geographic data and two are maintained code (Plan edits and the art generator). Review Plan editing boundaries separately. Preserve the historical data, patch lineage and evidence. |
| Native and browser repair | The protocol crate already owns the cursor repair policy and state machine. Native Tokio deadlines and browser millisecond-clock validation have different inputs. Retain those adapters and the negotiated paging compatibility. |
| Similar code in separate engines | Distinguish upstream-maintained files, assembled engine templates and copied host logic using the source and the build recipes. |

Local unit or source checks qualify the recorded boundary. Device acceptance and service journeys have their own requirements in the [setup guide](setup.md) and [acceptance manifest](../../apps/zoen/acceptance.json).
