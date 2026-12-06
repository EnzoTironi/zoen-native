use super::deployment::Binding;
use super::digest::digest;
use super::filesystem::{lock_file, options, regular, sync_directory, unavailable};
use super::lock::ScopedLock;
use super::state::State;
use super::subjects;
use super::{
    AnchorError, Checkpoint, Deployment, Prepared, Recovery, RuntimeDeployment, SubjectUpdate,
};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Writer ownership lasts until the last in-flight host reference is dropped.
/// Lock filenames must never be unlinked or replaced, including after crashes.
pub struct AnchorWriter {
    reader: AnchorReader,
    _writer: ScopedLock,
    retirement: Option<ScopedLock>,
}

#[derive(Clone)]
pub struct AnchorReader {
    pub(super) directory: PathBuf,
    pub(super) deployment: Binding,
}

impl AnchorReader {
    /// Compare trusted routing configuration without exposing the private path.
    /// This is not a checkpoint, custody or effect authorization check.
    pub fn same_configuration(&self, other: &Self) -> bool {
        self.directory == other.directory && self.deployment == other.deployment
    }
}

/// Relay/gateway effects retain this shared OS lock through the actual effect.
/// It is deliberately neither Clone nor Deserialize. Retirement takes exclusive.
pub struct GenerationGuard {
    _lock: ScopedLock,
}

impl AnchorReader {
    /// Inert hashes only, never admission or a replacement for current stores.
    ///
    /// # Errors
    /// Refuses invalid/private-file failures, another profile or pending work.
    pub fn subject_commitments(&self) -> Result<BTreeMap<String, String>, AnchorError> {
        let state = self.state()?;
        if state.deployment.schema() != 3 || state.prepared.is_some() {
            return Err(AnchorError::Unreconciled);
        }
        Ok(state.subjects)
    }

    /// Expected hashes of the exact retained pending transition. Recovery must
    /// compare actual authenticated store contents before committing it.
    ///
    /// # Errors
    /// Refuses corrupt history, a different pending transition or invalid updates.
    pub fn pending_subject_commitments(
        &self,
        expected: &Prepared,
    ) -> Result<BTreeMap<String, String>, AnchorError> {
        let state = self.state()?;
        if state.deployment.schema() != 3 || state.prepared.as_ref() != Some(expected) {
            return Err(AnchorError::Unreconciled);
        }
        subjects::apply(&state.subjects, &expected.subject_updates).ok_or(AnchorError::Invalid)
    }

    /// Observation only. A match does not certify native custody, authorize a
    /// mutation, or attest the caller's current SQL/FDB transaction.
    ///
    /// # Errors
    /// Refuses malformed digests, pending work or a mismatching current value.
    pub fn check_subject(&self, subject: &str, observed: Option<&str>) -> Result<(), AnchorError> {
        if !digest(subject) || observed.is_some_and(|value| !digest(value)) {
            return Err(AnchorError::Invalid);
        }
        let state = self.state()?;
        if state.deployment.schema() != 3
            || state.prepared.is_some()
            || state.subjects.get(subject).map(String::as_str) != observed
        {
            return Err(AnchorError::Unreconciled);
        }
        Ok(())
    }

    /// Read-only history matching an observed store state, including its exact
    /// pending half-commit. Pending facts cannot grant a publication permit.
    pub fn observed_transition(&self, observed: &Checkpoint) -> Result<Prepared, AnchorError> {
        let state = self.state()?;
        if let Some(prepared) = state.prepared {
            if prepared.next == *observed {
                return Ok(prepared);
            }
        }
        if observed.sequence > state.committed.sequence
            || observed.generation > state.committed.generation
        {
            return Err(AnchorError::Unreconciled);
        }
        // Archived facts remain readable after retirement. Publication still
        // requires the separate live-generation guard/consumption APIs.
        self.checkpoint_effect(observed)?
            .ok_or(AnchorError::Unreconciled)
    }

    /// Read-only domain from the trusted constructor. This does not migrate an
    /// anchor or attest current store state, principal authorization or effects.
    #[must_use]
    pub fn runtime_deployment(&self) -> Option<&RuntimeDeployment> {
        match &self.deployment {
            Binding::Runtime(deployment) => Some(deployment),
            Binding::Device(_) => None,
        }
    }

    pub fn open(directory: &Path, deployment: Deployment) -> Result<Self, AnchorError> {
        Self::open_bound(directory, Binding::Device(deployment))
    }

    /// A shared deployment does not certify a principal or authorize an effect.
    ///
    /// # Errors
    /// Refuses a missing/private-file failure, corrupt checkpoint or a different
    /// deployment/profile. It never creates replacement history.
    #[deny(clippy::pedantic, clippy::perf)]
    pub fn open_runtime(
        directory: &Path,
        deployment: RuntimeDeployment,
    ) -> Result<Self, AnchorError> {
        Self::open_bound(directory, Binding::Runtime(deployment))
    }

    fn open_bound(directory: &Path, deployment: Binding) -> Result<Self, AnchorError> {
        if !deployment.valid()
            || !fs::symlink_metadata(directory)
                .map_err(unavailable)?
                .is_dir()
        {
            return Err(AnchorError::Invalid);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if fs::symlink_metadata(directory)
                .map_err(unavailable)?
                .permissions()
                .mode()
                & 0o077
                != 0
            {
                return Err(AnchorError::Invalid);
            }
        }
        let reader = Self {
            directory: directory.into(),
            deployment,
        };
        reader.state()?;
        Ok(reader)
    }

    pub(super) fn state(&self) -> Result<State, AnchorError> {
        self.effect_directory()?;
        self.private_directory("checkpoints")?;
        let path = self.directory.join("checkpoint.json");
        regular(&path)?;
        let mut bytes = Vec::new();
        File::open(path)
            .map_err(unavailable)?
            .take(131_073)
            .read_to_end(&mut bytes)
            .map_err(unavailable)?;
        if bytes.len() > 131_072 {
            return Err(AnchorError::Invalid);
        }
        let state: State = serde_json::from_slice(&bytes).map_err(|_| AnchorError::Invalid)?;
        if !state.valid() || state.deployment != self.deployment {
            return Err(AnchorError::Invalid);
        }
        if let Some(committed) = &state.committed_effect {
            if self.checkpoint_effect(&state.committed)?.as_ref() != Some(committed) {
                return Err(AnchorError::Unreconciled);
            }
        }
        Ok(state)
    }

    pub(super) fn effect_directory(&self) -> Result<PathBuf, AnchorError> {
        self.private_directory("effects")
    }

    pub(super) fn private_directory(&self, name: &str) -> Result<PathBuf, AnchorError> {
        let directory = self.directory.join(name);
        let metadata = fs::symlink_metadata(&directory).map_err(unavailable)?;
        if !metadata.is_dir() {
            return Err(AnchorError::Invalid);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o077 != 0 {
                return Err(AnchorError::Invalid);
            }
        }
        Ok(directory)
    }

    pub fn checkpoint(&self) -> Result<Checkpoint, AnchorError> {
        let state = self.state()?;
        if state.prepared.is_some() {
            return Err(AnchorError::Unreconciled);
        }
        Ok(state.committed)
    }

    pub fn generation_guard(&self, expected: &Checkpoint) -> Result<GenerationGuard, AnchorError> {
        let lock = ScopedLock::shared(lock_file(&self.directory, "generation.lock")?)?;
        let state = self.state()?;
        if state.prepared.is_some() || state.committed != *expected {
            return Err(AnchorError::Unreconciled);
        }
        Ok(GenerationGuard { _lock: lock })
    }

    /// Hold the generation of an exact retained effect while unrelated effects
    /// advance the tip. This is not a publication permit or a store checkpoint
    /// attestation; the caller must also validate its actual current store read.
    pub fn historical_generation_guard(
        &self,
        expected: &Checkpoint,
    ) -> Result<GenerationGuard, AnchorError> {
        self.effect_generation_guard(expected)
    }

    pub(super) fn effect_generation_guard(
        &self,
        expected: &Checkpoint,
    ) -> Result<GenerationGuard, AnchorError> {
        let lock = ScopedLock::shared(lock_file(&self.directory, "generation.lock")?)?;
        let state = self.state()?;
        if state.committed.generation != expected.generation
            || state.committed.sequence < expected.sequence
            || self.checkpoint_effect(expected)?.is_none()
        {
            return Err(AnchorError::Unreconciled);
        }
        Ok(GenerationGuard { _lock: lock })
    }
}

impl AnchorWriter {
    /// Only a freshly created owned directory can bootstrap. The Runtime must
    /// independently prove an unused namespace before invoking this method.
    /// Missing state in an existing directory is never adopted or regenerated.
    pub fn create(directory: &Path, deployment: Deployment) -> Result<Self, AnchorError> {
        Self::create_bound(directory, Binding::Device(deployment))
    }

    /// Bootstrap one unused SQL/FDB runtime pairing, not one balance per agent.
    /// The caller must prove the entire namespace unused before creating it.
    ///
    /// # Errors
    /// Refuses invalid deployment data, an existing directory, failed private
    /// file creation, durability failure or competing writer ownership.
    #[deny(clippy::pedantic, clippy::perf)]
    pub fn create_runtime(
        directory: &Path,
        deployment: RuntimeDeployment,
    ) -> Result<Self, AnchorError> {
        Self::create_bound(directory, Binding::Runtime(deployment))
    }

    fn create_bound(directory: &Path, deployment: Binding) -> Result<Self, AnchorError> {
        let state = State::initial(deployment.clone()).ok_or(AnchorError::Invalid)?;
        let parent = directory.parent().ok_or(AnchorError::Invalid)?;
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(directory).map_err(unavailable)?;
        sync_directory(parent)?;
        builder
            .create(directory.join("effects"))
            .map_err(unavailable)?;
        sync_directory(&directory.join("effects"))?;
        builder
            .create(directory.join("checkpoints"))
            .map_err(unavailable)?;
        sync_directory(&directory.join("checkpoints"))?;
        for name in ["writer.lock", "generation.lock"] {
            options()
                .open(directory.join(name))
                .and_then(|file| file.sync_all())
                .map_err(unavailable)?;
        }
        let reader = AnchorReader {
            directory: directory.into(),
            deployment,
        };
        write(&reader.directory, &state)?;
        Self::open_bound(directory, reader.deployment)
    }

    pub fn open(directory: &Path, deployment: Deployment) -> Result<Self, AnchorError> {
        Self::open_bound(directory, Binding::Device(deployment))
    }

    /// Never adopts a missing checkpoint or changes an existing pairing.
    ///
    /// # Errors
    /// Refuses missing/corrupt/mismatched history, unavailable private files or
    /// another live writer. A failed open does not initialize a checkpoint.
    #[deny(clippy::pedantic, clippy::perf)]
    pub fn open_runtime(
        directory: &Path,
        deployment: RuntimeDeployment,
    ) -> Result<Self, AnchorError> {
        Self::open_bound(directory, Binding::Runtime(deployment))
    }

    fn open_bound(directory: &Path, deployment: Binding) -> Result<Self, AnchorError> {
        let reader = AnchorReader::open_bound(directory, deployment)?;
        let writer = ScopedLock::exclusive(lock_file(directory, "writer.lock")?)?;
        Ok(Self {
            reader,
            _writer: writer,
            retirement: None,
        })
    }

    pub fn reader(&self) -> AnchorReader {
        self.reader.clone()
    }

    pub fn pending(&self) -> Result<Option<Prepared>, AnchorError> {
        Ok(self.reader.state()?.prepared)
    }

    pub fn prepare(
        &mut self,
        effect: &str,
        sql: &Checkpoint,
        fdb: &Checkpoint,
        retirement: bool,
    ) -> Result<Prepared, AnchorError> {
        self.prepare_subjects(effect, sql, fdb, retirement, &[], None)
    }

    /// Hash commitments advance in the same durable checkpoint as their
    /// original SQL/FDB transactions. This creates no native/financial permit.
    pub fn prepare_subjects(
        &mut self,
        effect: &str,
        sql: &Checkpoint,
        fdb: &Checkpoint,
        retirement: bool,
        updates: &[SubjectUpdate],
        intent: Option<&str>,
    ) -> Result<Prepared, AnchorError> {
        let mut state = self.reader.state()?;
        if state.prepared.is_some() || state.recovery(sql, fdb) != Some(Recovery::Clean) {
            return Err(AnchorError::Unreconciled);
        }
        let prepared = state
            .prepare_subjects(effect, retirement, updates, intent)
            .ok_or(AnchorError::Invalid)?;
        if retirement {
            let lock =
                ScopedLock::exclusive(lock_file(&self.reader.directory, "generation.lock")?)?;
            self.retirement = Some(lock);
        }
        state.prepared = Some(prepared.clone());
        write(&self.reader.directory, &state)?;
        Ok(prepared)
    }

    /// Reconcile actual store observations. Partial states stay PREPARED until
    /// the Runtime verifies/reconciles the original claim/admission; this method
    /// neither overwrites a store nor fabricates a provider/relay permission.
    pub fn reconcile(
        &mut self,
        sql: &Checkpoint,
        fdb: &Checkpoint,
    ) -> Result<Recovery, AnchorError> {
        let mut state = self.reader.state()?;
        let result = state.recovery(sql, fdb).ok_or(AnchorError::Unreconciled)?;
        // An old matching pair cannot prove that a subject update never
        // happened. Keep its exact intent; only original forward recovery may
        // resolve it. In particular, absence cannot reset native/private state.
        if result == Recovery::BothBefore
            && state
                .prepared
                .as_ref()
                .is_some_and(|p| !p.subject_updates.is_empty())
        {
            return Ok(result);
        }
        if state
            .prepared
            .as_ref()
            .is_some_and(|prepared| prepared.retirement)
            && self.retirement.is_none()
        {
            let lock =
                ScopedLock::exclusive(lock_file(&self.reader.directory, "generation.lock")?)?;
            self.retirement = Some(lock);
        }
        if matches!(result, Recovery::BothBefore | Recovery::BothAfter) {
            let prepared = state.prepared.take().ok_or(AnchorError::Invalid)?;
            if result == Recovery::BothBefore
                && self.reader.checkpoint_effect(&prepared.next)?.is_some()
            {
                return Err(AnchorError::Unreconciled);
            }
            if result == Recovery::BothAfter {
                self.reader.retain_checkpoint(&prepared)?;
                state.subjects = subjects::apply(&state.subjects, &prepared.subject_updates)
                    .ok_or(AnchorError::Invalid)?;
                state.committed = prepared.next.clone();
                state.committed_effect = Some(prepared);
            }
            write(&self.reader.directory, &state)?;
        }
        if matches!(
            result,
            Recovery::Clean | Recovery::BothBefore | Recovery::BothAfter
        ) {
            // A prior rename may have committed even when its directory fsync or
            // unlock acknowledgement failed. Re-establish durability on Clean
            // before releasing retained ownership; never unlock a partial state.
            if let Some(lock) = self.retirement.as_mut() {
                if result == Recovery::Clean {
                    #[cfg(test)]
                    super::faults::check(super::faults::Point::DirectorySync)?;
                    sync_directory(&self.reader.directory)?;
                }
                lock.unlock()?;
            }
            self.retirement = None;
        }
        Ok(result)
    }
}

struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn write(directory: &Path, state: &State) -> Result<(), AnchorError> {
    if !state.valid() {
        return Err(AnchorError::Invalid);
    }
    let bytes = serde_json::to_vec(state).map_err(|_| AnchorError::Invalid)?;
    if bytes.len() > 131_072 {
        return Err(AnchorError::Invalid);
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut selected = None;
    for _ in 0..128 {
        let path = directory.join(format!(
            ".checkpoint-{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match options().open(&path) {
            Ok(file) => {
                selected = Some((file, Temporary(path)));
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(unavailable(error)),
        }
    }
    let (mut file, temporary) = selected.ok_or(AnchorError::Unavailable)?;
    #[cfg(test)]
    super::faults::check(super::faults::Point::Write)?;
    file.write_all(&bytes).map_err(unavailable)?;
    #[cfg(test)]
    super::faults::check(super::faults::Point::FileSync)?;
    file.sync_all().map_err(unavailable)?;
    drop(file);
    fs::rename(&temporary.0, directory.join("checkpoint.json")).map_err(unavailable)?;
    #[cfg(test)]
    super::faults::check(super::faults::Point::DirectorySync)?;
    // A failed acknowledgement after rename never rolls back or deletes state.
    sync_directory(directory)
}
