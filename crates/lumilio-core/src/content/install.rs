use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::Content;
use super::{DependencyNeed, DependencyReport, InstalledProject};
use crate::activity::CancellationToken;
use crate::activity::{RetryAction, TaskAction, TaskCategory, TaskLabel};
use crate::blocking::blocking;
use crate::clock::now;
use crate::content::ContentError;
use crate::content::discover::{
    Catalog, FileHashes, ProjectKind, Version, VersionFile, fits, install_request, pick_version,
};
use crate::error::{ServiceError, read_unless_cancelled};
use crate::instances::InstanceRecord;
use crate::instances::history::{ChangeKind, HistoryEvent, HistoryLog};
use crate::transfer::{SourceChain, TransferRequest, Transport};

impl<T: Transport + Clone> Content<T> {
    /// Downloads one version's file to a place the person chose, instead of
    /// into a game. Returns the file's name. A file already there is replaced
    /// (the person was asked by the save dialog).
    pub(crate) async fn save_version_as(
        &self,
        source: &str,
        project: &str,
        version_id: &str,
        destination: &Path,
        cancel: CancellationToken,
    ) -> Result<String, ServiceError> {
        let task = self
            .tasks
            .begin(
                TaskCategory::Download,
                TaskLabel::Typed {
                    action: TaskAction::DownloadContent,
                    subject: project.to_owned(),
                },
                None,
                Some(&cancel),
            )
            .retrying(RetryAction::SaveVersion {
                source: source.to_owned(),
                project: project.to_owned(),
                version_id: version_id.to_owned(),
                path: destination.display().to_string(),
            });
        let result = self
            .save_version_inner(task.id, source, project, version_id, destination, cancel)
            .await;
        self.tasks.end(task, &result);
        result
    }

    pub(crate) async fn save_version_inner(
        &self,
        task: u64,
        source: &str,
        project: &str,
        version_id: &str,
        destination: &Path,
        cancel: CancellationToken,
    ) -> Result<String, ServiceError> {
        let chain = read_unless_cancelled(&cancel, self.network.chain()).await?;
        let client = read_unless_cancelled(&cancel, self.content_client(source)).await?;
        let versions = read_unless_cancelled(&cancel, async {
            client.versions(project).await.map_err(ServiceError::from)
        })
        .await?;
        let version = versions
            .iter()
            .find(|version| version.id == version_id)
            .ok_or(ServiceError::NoCompatibleVersion)?;
        let file = version
            .install_file()
            .ok_or_else(|| ServiceError::Install("this version has no file".to_owned()))?;
        let sources = read_unless_cancelled(&cancel, self.file_sources(&chain, file)).await?;
        let mut request = TransferRequest::new(
            format!("save:{}:{}", version.project_id, version.id),
            sources,
            destination,
        )
        .map_err(|error| ServiceError::Install(error.to_string()))?;
        if file.size > 0 {
            request = request.expect_size(file.size);
        }
        if let Some(sha1) = &file.sha1 {
            request = request
                .expect_sha1(sha1)
                .map_err(|error| ServiceError::Install(error.to_string()))?;
        }
        let engine = self.network.transfer_engine().await;
        self.tasks
            .metered(task, engine.subscribe(), engine.transfer(request, cancel))
            .await
            .map_err(ServiceError::from)?;
        Ok(file.filename.clone())
    }

    /// What of this kind the game already has, by project of one source:
    /// the file and, if a newer compatible version exists, its version id.
    /// Every file is asked about, whichever source the content list names
    /// for it; files the source does not know are not listed. Needs the
    /// network.
    pub(crate) async fn installed_projects(
        &self,
        instance_id: &str,
        kind: ProjectKind,
        source: &str,
    ) -> Result<BTreeMap<String, InstalledProject>, ServiceError> {
        let client = self.content_client(source).await?;
        let record = self.instances.record(instance_id).await?;
        let files = self.hashed_content(instance_id, kind).await?;
        let asked: Vec<(String, PathBuf)> = files
            .iter()
            .filter_map(|file| Some((file.sha1.clone()?, file.path.clone())))
            .collect();
        let hashes = self.file_hashes(&client, &asked).await;
        let identified = client.identify(&hashes).await.map_err(|error| {
            ServiceError::Remote(format!(
                "{} could not be asked which files are known: {error}",
                client.name()
            ))
        })?;
        let enabled: Vec<FileHashes> = hashes
            .into_iter()
            .filter(|hash| identified.contains_key(&hash.sha1))
            .filter(|hash| {
                files
                    .iter()
                    .any(|file| file.item.enabled && file.sha1.as_ref() == Some(&hash.sha1))
            })
            .collect();
        let latest = client
            .latest_for(&enabled, record.loader, &record.game_version)
            .await
            .unwrap_or_default();
        Ok(files
            .into_iter()
            .filter_map(|file| {
                let sha1 = file.sha1?;
                let version = identified.get(&sha1)?;
                let update = latest
                    .get(&sha1)
                    .filter(|newest| {
                        file.item.enabled
                            && !newest
                                .files
                                .iter()
                                .any(|candidate| candidate.sha1.as_deref() == Some(sha1.as_str()))
                    })
                    .map(|newest| newest.id.clone());
                Some((
                    version.project_id.clone(),
                    InstalledProject {
                        file_name: file.item.file_name,
                        version_id: version.id.clone(),
                        update,
                    },
                ))
            })
            .collect())
    }

    /// The required dependencies the game lacks (see [`Self::dependency_report`]).
    pub(crate) async fn missing_dependencies(
        &self,
        instance_id: &str,
        kind: ProjectKind,
        source: &str,
        project: &str,
        version_id: Option<&str>,
    ) -> Result<Vec<DependencyNeed>, ServiceError> {
        Ok(self
            .dependency_report(instance_id, kind, source, project, version_id)
            .await?
            .needs)
    }

    /// What installing the version `install_content` would pick (or
    /// `version_id`) means for the game's other mods: the required
    /// dependencies it lacks (nearest first, up to four levels), the optional
    /// ones it lacks (the version's own only), and installed mods it declares
    /// itself incompatible with. Only mods have any of these. A dependency
    /// with no version for this game is listed with `version: None` so the
    /// person is told instead of left to crash.
    pub(crate) async fn dependency_report(
        &self,
        instance_id: &str,
        kind: ProjectKind,
        source: &str,
        project: &str,
        version_id: Option<&str>,
    ) -> Result<DependencyReport, ServiceError> {
        const DEPTH: usize = 4;
        if kind != ProjectKind::Mod {
            return Ok(DependencyReport::default());
        }
        let record = self.instances.record(instance_id).await?;
        let client = self.content_client(source).await?;
        let versions = client.versions(project).await?;
        let root = match version_id {
            Some(id) => versions
                .iter()
                .find(|version| version.id == id)
                .filter(|version| fits(version, kind, &record.game_version, record.loader)),
            None => pick_version(&versions, kind, &record.game_version, record.loader),
        }
        .ok_or(ServiceError::NoCompatibleVersion)?;

        // What the game already has, by this source's projects (files it
        // does not know cannot be matched, so a dependency they satisfy is
        // offered anyway).
        let files = self.hashed_content(instance_id, ProjectKind::Mod).await?;
        let asked: Vec<(String, PathBuf)> = files
            .iter()
            .filter(|file| file.item.enabled)
            .filter_map(|file| Some((file.sha1.clone()?, file.path.clone())))
            .collect();
        let hashes = self.file_hashes(&client, &asked).await;
        let installed: BTreeSet<String> = client
            .identify(&hashes)
            .await
            .map(|found| found.values().map(|v| v.project_id.clone()).collect())
            .unwrap_or_default();
        let mut have = installed.clone();
        have.insert(root.project_id.clone());

        let resolve = |dependency: &crate::content::discover::Dependency,
                       candidates: &[Version]| {
            dependency
                .version_id
                .as_deref()
                .and_then(|wanted| candidates.iter().find(|v| v.id == wanted))
                .filter(|v| fits(v, kind, &record.game_version, record.loader))
                .or_else(|| pick_version(candidates, kind, &record.game_version, record.loader))
                .cloned()
        };

        let mut found: Vec<(String, Option<Version>)> = Vec::new();
        let mut level: Vec<Version> = vec![root.clone()];
        for _ in 0..DEPTH {
            let mut next = Vec::new();
            for version in &level {
                for dependency in version.required_dependencies() {
                    let Some(dependency_project) = dependency.project_id.clone() else {
                        continue;
                    };
                    if !have.insert(dependency_project.clone()) {
                        continue;
                    }
                    let candidates = client.versions(&dependency_project).await?;
                    let chosen = resolve(dependency, &candidates);
                    if let Some(chosen) = &chosen {
                        next.push(chosen.clone());
                    }
                    found.push((dependency_project, chosen));
                }
            }
            if next.is_empty() {
                break;
            }
            level = next;
        }

        // Optional ones of the version itself, and what it cannot live with.
        let mut optional: Vec<(String, Option<Version>)> = Vec::new();
        let mut conflicts: Vec<String> = Vec::new();
        for dependency in &root.dependencies {
            let Some(other) = dependency.project_id.clone() else {
                continue;
            };
            match dependency.kind {
                crate::content::discover::DependencyKind::Optional
                    if have.insert(other.clone()) =>
                {
                    if let Ok(candidates) = client.versions(&other).await {
                        optional.push((other, resolve(dependency, &candidates)));
                    }
                }
                crate::content::discover::DependencyKind::Incompatible
                    if installed.contains(&other) =>
                {
                    conflicts.push(other);
                }
                _ => {}
            }
        }

        let ids: Vec<String> = found
            .iter()
            .chain(optional.iter())
            .map(|(id, _)| id.clone())
            .chain(conflicts.iter().cloned())
            .collect();
        let titles: BTreeMap<String, String> = client
            .project_summaries(&ids)
            .await
            .map(|summaries| summaries.into_iter().map(|s| (s.id, s.title)).collect())
            .unwrap_or_default();
        let title_of = |id: &str| titles.get(id).cloned().unwrap_or_else(|| id.to_owned());
        let need = |(project_id, version): (String, Option<Version>)| DependencyNeed {
            title: title_of(&project_id),
            project_id,
            version,
        };
        Ok(DependencyReport {
            needs: found.into_iter().map(need).collect(),
            optional: optional.into_iter().map(need).collect(),
            conflicts: conflicts.iter().map(|id| title_of(id)).collect(),
        })
    }

    pub(crate) async fn install_from(
        &self,
        instance_id: &str,
        kind: ProjectKind,
        source: &str,
        project: &str,
        version_id: Option<&str>,
        cancel: CancellationToken,
    ) -> Result<String, ServiceError> {
        let _lease = self.instances.reserve(instance_id)?;
        let record = self
            .instances
            .lock()
            .await
            .get(instance_id)
            .cloned()
            .ok_or_else(|| ServiceError::NoSuchInstance(instance_id.to_owned()))?;
        let task = self
            .tasks
            .begin(
                TaskCategory::Download,
                TaskLabel::Typed {
                    action: TaskAction::InstallContent,
                    subject: project.to_owned(),
                },
                Some(instance_id.to_owned()),
                Some(&cancel),
            )
            .retrying(RetryAction::InstallContent {
                instance: instance_id.to_owned(),
                kind,
                source: source.to_owned(),
                project: project.to_owned(),
                version: version_id.map(str::to_owned),
            });
        let result = self
            .install_content_inner(task.id, &record, kind, source, project, version_id, cancel)
            .await;
        self.tasks.end(task, &result);
        result
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn install_content_inner(
        &self,
        task: u64,
        record: &InstanceRecord,
        kind: ProjectKind,
        source: &str,
        project: &str,
        version_id: Option<&str>,
        cancel: CancellationToken,
    ) -> Result<String, ServiceError> {
        let chain = read_unless_cancelled(&cancel, self.network.chain()).await?;
        let client = read_unless_cancelled(&cancel, self.content_client(source)).await?;
        let versions = read_unless_cancelled(&cancel, async {
            client.versions(project).await.map_err(ServiceError::from)
        })
        .await?;
        let version = match version_id {
            Some(id) => versions
                .iter()
                .find(|version| version.id == id)
                .filter(|version| fits(version, kind, &record.game_version, record.loader)),
            None => pick_version(&versions, kind, &record.game_version, record.loader),
        }
        .ok_or(ServiceError::NoCompatibleVersion)?;
        let game_dir = self.layout.game(&record.id);
        let sources = match version.install_file() {
            Some(file) => read_unless_cancelled(&cancel, self.file_sources(&chain, file)).await?,
            None => Vec::new(),
        };
        let request: TransferRequest = install_request(kind, version, &game_dir, sources)
            .map_err(|error| ServiceError::Install(error.to_string()))?;
        let name = request
            .destination()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        // A same-named file with other content is the user's: never replace it
        // silently. Identical content is reused by the transfer.
        crate::content::folder(&game_dir, kind)?;
        let target = request.destination().to_path_buf();
        let expected = request.expected_sha1().map(str::to_owned);
        let in_the_way = blocking(move || {
            if target.symlink_metadata().is_err() {
                return Ok(false);
            }
            let same = target.is_file()
                && expected.is_some_and(|expected| {
                    crate::content::sha1_hex(&target).is_ok_and(|actual| actual == expected)
                });
            Ok(!same)
        })
        .await?;
        if in_the_way {
            return Err(ContentError::Conflict(name).into());
        }
        let engine = self.network.transfer_engine().await;
        self.tasks
            .metered(task, engine.subscribe(), engine.transfer(request, cancel))
            .await
            .map_err(ServiceError::from)?;
        HistoryLog::for_instance(self.layout.root(), &record.id).append(&HistoryEvent::Change {
            at: now(),
            kind: ChangeKind::ContentAdded,
            subject: name.clone(),
        })?;
        Ok(name)
    }

    /// Replaces an installed file with another version of the same project
    /// (IA P-VERSION-SWITCH: "update" and "switch version" are this one
    /// operation). The new file is downloaded and verified first; only then is
    /// the old one removed. A disabled file stays disabled. A different file
    /// already using the new name is never overwritten (`Conflict`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn switch_content_version(
        &self,
        instance_id: &str,
        kind: ProjectKind,
        file_name: &str,
        source: &str,
        project: &str,
        version_id: &str,
        cancel: CancellationToken,
    ) -> Result<String, ServiceError> {
        self.replace_content(
            instance_id,
            kind,
            file_name,
            source,
            project,
            version_id,
            cancel,
            false,
        )
        .await
    }

    /// Downloads the installed version again, even when the current file is intact.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn reinstall_content(
        &self,
        instance_id: &str,
        kind: ProjectKind,
        file_name: &str,
        source: &str,
        project: &str,
        version_id: &str,
        cancel: CancellationToken,
    ) -> Result<String, ServiceError> {
        self.replace_content(
            instance_id,
            kind,
            file_name,
            source,
            project,
            version_id,
            cancel,
            true,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn replace_content(
        &self,
        instance_id: &str,
        kind: ProjectKind,
        file_name: &str,
        source: &str,
        project: &str,
        version_id: &str,
        cancel: CancellationToken,
        reinstall: bool,
    ) -> Result<String, ServiceError> {
        let _lease = self.instances.reserve(instance_id)?;
        self.instances.record(instance_id).await?;
        let task = self
            .tasks
            .begin(
                TaskCategory::Update,
                TaskLabel::Typed {
                    action: TaskAction::SwitchContentVersion,
                    subject: file_name.to_owned(),
                },
                Some(instance_id.to_owned()),
                Some(&cancel),
            )
            .retrying(if reinstall {
                RetryAction::ReinstallContent {
                    instance: instance_id.to_owned(),
                    kind,
                    file_name: file_name.to_owned(),
                    source: source.to_owned(),
                    project: project.to_owned(),
                    version_id: version_id.to_owned(),
                }
            } else {
                RetryAction::SwitchContent {
                    instance: instance_id.to_owned(),
                    kind,
                    file_name: file_name.to_owned(),
                    source: source.to_owned(),
                    project: project.to_owned(),
                    version_id: version_id.to_owned(),
                }
            });
        let result = self
            .switch_inner(
                task.id,
                instance_id,
                kind,
                file_name,
                source,
                project,
                version_id,
                cancel,
                reinstall,
            )
            .await;
        self.tasks.end(task, &result);
        result
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn switch_inner(
        &self,
        task: u64,
        instance_id: &str,
        kind: ProjectKind,
        file_name: &str,
        source: &str,
        project: &str,
        version_id: &str,
        cancel: CancellationToken,
        reinstall: bool,
    ) -> Result<String, ServiceError> {
        let chain = read_unless_cancelled(&cancel, self.network.chain()).await?;
        let client = read_unless_cancelled(&cancel, self.content_client(source)).await?;
        let versions = read_unless_cancelled(&cancel, async {
            client.versions(project).await.map_err(ServiceError::from)
        })
        .await?;
        let version = versions
            .into_iter()
            .find(|version| version.id == version_id)
            .ok_or(ServiceError::NoCompatibleVersion)?;
        let game_dir = self.layout.game(instance_id);
        let folder = crate::content::folder(&game_dir, kind)?;
        let disabled = file_name.ends_with(crate::content::DISABLED_SUFFIX);
        let new_name = version
            .install_file()
            .map(|file| file.filename.clone())
            .ok_or(ServiceError::NoCompatibleVersion)?;
        // Another file already using the new name is the user's.
        let current = file_name
            .strip_suffix(crate::content::DISABLED_SUFFIX)
            .unwrap_or(file_name);
        if new_name != current {
            let taken = [
                new_name.clone(),
                format!("{new_name}{}", crate::content::DISABLED_SUFFIX),
            ]
            .into_iter()
            .any(|name| folder.join(name).symlink_metadata().is_ok());
            if taken {
                return Err(ContentError::Conflict(new_name).into());
            }
        }
        let current_sha1 = {
            let path = folder.join(file_name);
            blocking(move || crate::content::sha1_hex(&path)).await?
        };
        let sources = match version.install_file() {
            Some(file) => read_unless_cancelled(&cancel, self.file_sources(&chain, file)).await?,
            None => Vec::new(),
        };
        let update = crate::content::updates::ContentUpdate {
            kind,
            file_name: file_name.to_owned(),
            current_sha1,
            latest: version,
        };
        let engine = self.network.transfer_engine().await;
        let written = self
            .tasks
            .metered(
                task,
                engine.subscribe(),
                crate::content::updates::apply_with_refresh(
                    &engine, &update, &game_dir, sources, cancel, reinstall,
                ),
            )
            .await
            .map_err(|error| ServiceError::Install(error.to_string()))?;
        if disabled && written != file_name {
            // A rename: quick enough to do here.
            crate::content::set_enabled(&game_dir, kind, &written, false)?;
        }
        crate::instances::history::record_change(
            self.layout.root(),
            instance_id,
            ChangeKind::ContentUpdated,
            &written,
        );
        Ok(written)
    }

    /// Where a file can be downloaded from: its own address (with mirrors),
    /// or, when the author lets people download it only on the source's
    /// site, the same file (by SHA-1) where the author also published it
    /// (plan curseforge-source D3). Otherwise the person has to download it
    /// by hand, and is told where.
    pub(crate) async fn file_sources(
        &self,
        chain: &SourceChain,
        file: &VersionFile,
    ) -> Result<Vec<String>, ServiceError> {
        if file.downloadable() {
            return Ok(chain.candidates(&file.url));
        }
        if let Some(sha1) = &file.sha1
            && let Some(url) = self
                .elsewhere(std::slice::from_ref(sha1))
                .await
                .remove(sha1)
        {
            return Ok(chain.candidates(&url));
        }
        Err(ServiceError::ManualDownload {
            file: file.filename.clone(),
            page: file.download_page.clone(),
        })
    }

    /// The same files, by SHA-1, on a Modrinth-catalog source that lets
    /// launchers download them: their addresses by SHA-1. Asking is best
    /// effort; files it does not have are absent.
    pub(crate) async fn elsewhere(&self, sha1s: &[String]) -> BTreeMap<String, String> {
        let Some(client) = self.plugins.catalog_client(Catalog::Modrinth).await else {
            return BTreeMap::new();
        };
        let hashes: Vec<FileHashes> = sha1s.iter().map(FileHashes::sha1).collect();
        let Ok(found) = client.identify(&hashes).await else {
            return BTreeMap::new();
        };
        found
            .into_iter()
            .filter_map(|(sha1, version)| {
                let file = version.files.iter().find(|file| {
                    file.downloadable()
                        && file
                            .sha1
                            .as_deref()
                            .is_some_and(|candidate| candidate.eq_ignore_ascii_case(&sha1))
                })?;
                Some((sha1, file.url.clone()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
