use crate::{
    DEFAULT_LANGUAGE, EMBEDDED_CHINESE_FILES, EMBEDDED_CHINESE_MANIFEST, EMBEDDED_FILES,
    EMBEDDED_MANIFEST, LanguageError, LanguageErrorKind, LocalizedMessage, LocalizedText,
    MessageArg, RepairDiagnostic, RepairKind, canonical_language_code,
};
use crate::{
    catalog::parse_manifest,
    resource::{self, Source},
};
use fluent_bundle::{FluentArgs, FluentResource, concurrent::FluentBundle};
use std::{
    collections::{BTreeSet, HashMap},
    fmt,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

type Bundle = FluentBundle<Arc<FluentResource>>;

/// Each built-in application supplies its own paired Fluent sources.
#[derive(Clone, Copy, Debug)]
pub struct ApplicationResources {
    pub english: &'static str,
    pub chinese: &'static str,
}

impl ApplicationResources {
    /// Run application tests with the same localized messages as a hosted instance.
    pub fn with_language<T>(
        self,
        code: &str,
        test: impl FnOnce() -> T,
    ) -> Result<T, LanguageError> {
        let code = canonical_language_code(code)?;
        let current = if code == "zh-CN" {
            sources_from_files(EMBEDDED_CHINESE_FILES)
        } else {
            Vec::new()
        };
        let mut snapshot =
            LanguageSnapshot::from_sources(code, 1, current, Vec::new(), embedded_sources())?;
        snapshot.add_application(self)?;
        Ok(crate::with_snapshot(&Arc::new(snapshot), test))
    }

    pub fn validate(self) -> Result<(), LanguageError> {
        let english = memory_sources("en-US", [self.english.to_owned()]);
        let chinese = memory_sources("zh-CN", [self.chinese.to_owned()]);
        let expected = resource::validate(&english, None, true)?;
        let actual = resource::validate(&chinese, Some(&english), true)?;
        if expected != actual {
            return Err(LanguageError::new(
                LanguageErrorKind::Parameters,
                None,
                "Application translations must have matching IDs and arguments",
            ));
        }
        Ok(())
    }
}

/// All resources are owned. Rendering never reads files, consults environment, or mutates locale state.
pub struct LanguageSnapshot {
    code: String,
    generation: u64,
    current: Arc<Bundle>,
    english: Arc<Bundle>,
    embedded: Arc<Bundle>,
    emergency: Arc<Bundle>,
    current_sources: Vec<Source>,
    english_sources: Vec<Source>,
    embedded_sources: Vec<Source>,
}

impl fmt::Debug for LanguageSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LanguageSnapshot")
            .field("code", &self.code)
            .field("generation", &self.generation)
            .field("current_sources", &self.current_sources)
            .field("english_sources", &self.english_sources)
            .finish_non_exhaustive()
    }
}
impl PartialEq for LanguageSnapshot {
    fn eq(&self, other: &Self) -> bool {
        self.code == other.code
            && self.generation == other.generation
            && self.current_sources == other.current_sources
            && self.english_sources == other.english_sources
            && self.embedded_sources == other.embedded_sources
    }
}
impl Eq for LanguageSnapshot {}

#[derive(Debug)]
pub struct LanguageLoad {
    pub snapshot: LanguageSnapshot,
    pub diagnostics: Vec<RepairDiagnostic>,
}

/// Owned Fluent text for passing a snapshot to another process without filesystem access.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LanguageSnapshotData {
    pub code: String,
    pub generation: u64,
    pub current: Vec<String>,
    pub english: Vec<String>,
}

impl LanguageSnapshotData {
    /// Validate supplied text and rebuild bundles entirely in memory.
    pub fn restore(&self) -> Result<LanguageSnapshot, LanguageError> {
        let code = canonical_language_code(&self.code)?;
        let current = memory_sources("current", self.current.iter().cloned());
        let mut english = memory_sources("english", self.english.iter().cloned());
        let embedded = embedded_sources();
        resource::validate(&english, Some(&embedded), true)?;
        let existing = resource::identifiers(&english);
        for fallback in &embedded {
            let empty = Source {
                path: fallback.path.clone(),
                text: String::new(),
            };
            if let Some(text) = resource::append_missing(&empty, fallback, &existing)? {
                english.push(Source {
                    path: fallback.path.clone(),
                    text,
                });
            }
        }
        resource::validate(&current, Some(&english), true)?;
        LanguageSnapshot::from_sources(code, self.generation, current, english, embedded)
    }

    /// Rebuild bundles from `LanguageSnapshot::export` received from a trusted process.
    /// Use `restore` for other inputs, which need reference and argument validation.
    pub fn restore_validated(self) -> Result<LanguageSnapshot, LanguageError> {
        LanguageSnapshot::from_sources(
            canonical_language_code(&self.code)?,
            self.generation,
            memory_sources("current", self.current),
            memory_sources("english", self.english),
            embedded_sources(),
        )
    }
}

impl LanguageSnapshot {
    /// Attach application messages before publishing the snapshot. The exported
    /// snapshot carries the same translations to worker processes.
    pub fn add_application(
        &mut self,
        resources: ApplicationResources,
    ) -> Result<(), LanguageError> {
        let text = if self.code == "zh-CN" {
            resources.chinese
        } else {
            resources.english
        };
        let mut source = Source {
            path: "<application>".into(),
            text: text.to_owned(),
        };
        // A local language pack may already translate some application messages.
        let existing = resource::identifiers(std::slice::from_ref(&source))
            .into_iter()
            .filter(|id| self.current.has_message(id))
            .collect::<BTreeSet<_>>();
        if !existing.is_empty() {
            let empty = Source {
                path: source.path.clone(),
                text: String::new(),
            };
            let Some(missing) = resource::append_missing(&empty, &source, &existing)? else {
                return Ok(());
            };
            source.text = missing;
        }
        let resource = FluentResource::try_new(source.text.clone()).map_err(|(_, errors)| {
            LanguageError::new(
                LanguageErrorKind::Syntax,
                None,
                format!("Invalid application resource: {errors:?}"),
            )
        })?;
        Arc::get_mut(&mut self.current)
            .expect("current bundle is private to its snapshot")
            .add_resource(Arc::new(resource))
            .map_err(|errors| {
                LanguageError::new(
                    LanguageErrorKind::Duplicate,
                    None,
                    format!("Duplicate application messages: {errors:?}"),
                )
            })?;
        self.current_sources.push(source);
        Ok(())
    }

    pub fn code(&self) -> &str {
        &self.code
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn export(&self) -> LanguageSnapshotData {
        LanguageSnapshotData {
            code: self.code.clone(),
            generation: self.generation,
            current: self
                .current_sources
                .iter()
                .map(|source| source.text.clone())
                .collect(),
            english: self
                .english_sources
                .iter()
                .map(|source| source.text.clone())
                .collect(),
        }
    }

    /// Repair built-in defaults, then validate the requested locale before returning a candidate.
    pub fn load(
        root: impl AsRef<Path>,
        code: &str,
        generation: u64,
    ) -> Result<LanguageLoad, LanguageError> {
        let mut diagnostics = Vec::new();
        let snapshot =
            match Self::load_inner(root.as_ref(), code, generation, false, &mut diagnostics) {
                Ok(snapshot) => snapshot,
                Err(mut error) => {
                    // Repairing built-in locales is an independent side effect, even when the
                    // requested language cannot become a publishable candidate.
                    diagnostics.append(&mut error.diagnostics);
                    error.diagnostics = diagnostics;
                    return Err(error);
                }
            };
        Ok(LanguageLoad {
            snapshot,
            diagnostics,
        })
    }

    /// Startup keeps valid translation files and always returns an in-memory English fallback.
    pub fn load_startup(root: impl AsRef<Path>, code: &str, generation: u64) -> LanguageLoad {
        let root = root.as_ref();
        // The startup operation owns diagnostics so a failed locale candidate cannot
        // discard repairs already persisted while preparing its English fallback.
        let mut diagnostics = Vec::new();
        let snapshot = match Self::load_inner(root, code, generation, true, &mut diagnostics) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                let mut fallback_diagnostics = Vec::new();
                let snapshot = Self::load_inner(
                    root,
                    DEFAULT_LANGUAGE,
                    generation,
                    true,
                    &mut fallback_diagnostics,
                )
                .unwrap_or_else(|_| Self::embedded(generation));
                // A read-only root can produce the same failure on both attempts.
                // Preserve distinct outcomes while reporting identical issues once.
                for diagnostic in fallback_diagnostics {
                    if !diagnostics.contains(&diagnostic) {
                        diagnostics.push(diagnostic);
                    }
                }
                diagnostics.push(RepairDiagnostic {
                    kind: RepairKind::StartupFallback,
                    path: error.path.clone().unwrap_or_else(|| root.to_owned()),
                    message: error.to_string(),
                    repaired: false,
                });
                snapshot
            }
        };
        LanguageLoad {
            snapshot,
            diagnostics,
        }
    }

    /// Construct a fallback without any filesystem access, including on first use.
    pub fn embedded(generation: u64) -> Self {
        let sources = embedded_sources();
        Self::from_sources(
            DEFAULT_LANGUAGE.to_owned(),
            generation,
            Vec::new(),
            sources.clone(),
            sources,
        )
        .unwrap_or_else(|_| {
            // Invalid build-time resources must not make the recovery UI panic.
            let sources = vec![Source {
                path: PathBuf::from("<built-in>"),
                text: include_str!("emergency.ftl").to_owned(),
            }];
            Self::from_sources(
                DEFAULT_LANGUAGE.to_owned(),
                generation,
                Vec::new(),
                sources.clone(),
                sources,
            )
            .expect("static emergency Fluent resource is valid")
        })
    }

    fn load_inner(
        root: &Path,
        code: &str,
        generation: u64,
        lenient: bool,
        diagnostics: &mut Vec<RepairDiagnostic>,
    ) -> Result<Self, LanguageError> {
        let code = canonical_language_code(code)?;
        let embedded = embedded_sources();
        let english = repair_locale(
            root,
            DEFAULT_LANGUAGE,
            EMBEDDED_MANIFEST,
            &embedded,
            diagnostics,
        );
        let chinese_embedded = sources_from_files(EMBEDDED_CHINESE_FILES);
        let chinese = repair_locale(
            root,
            "zh-CN",
            EMBEDDED_CHINESE_MANIFEST,
            &chinese_embedded,
            diagnostics,
        );
        let mut current = Vec::new();
        if code != DEFAULT_LANGUAGE {
            let directory = root.join("locales").join(&code);
            if code == "zh-CN" {
                if !lenient {
                    // Built-in files have an in-memory fallback. Unreadable custom
                    // files must still reject an explicit reload, as before.
                    if let Some(diagnostic) = diagnostics.iter().find(|diagnostic| {
                        diagnostic.kind == RepairKind::InvalidResource
                            && diagnostic.path.starts_with(&directory)
                            && diagnostic
                                .path
                                .extension()
                                .is_some_and(|extension| extension == "ftl")
                            && !chinese_embedded
                                .iter()
                                .any(|source| directory.join(&source.path) == diagnostic.path)
                    }) {
                        return Err(LanguageError::new(
                            LanguageErrorKind::Io,
                            Some(diagnostic.path.clone()),
                            diagnostic.message.clone(),
                        ));
                    }
                }
                current = chinese;
            } else {
                let path = directory.join("manifest.toml");
                let manifest = fs::read_to_string(&path).map_err(|error| {
                    LanguageError::new(
                        LanguageErrorKind::Manifest,
                        Some(path.clone()),
                        error.to_string(),
                    )
                })?;
                parse_manifest(&manifest, &code, &path)?;
                current = if lenient {
                    let (sources, errors) = resource::read_sources_tolerant(&directory);
                    diagnostics.extend(errors.into_iter().map(|error| RepairDiagnostic {
                        kind: RepairKind::InvalidResource,
                        path: error.path.unwrap_or_else(|| directory.clone()),
                        message: error.message,
                        repaired: false,
                    }));
                    sources
                } else {
                    resource::read_sources(&directory)?
                };
            }
            loop {
                match resource::validate(&current, Some(&english), true) {
                    Ok(_) => break,
                    Err(error) if lenient => {
                        let before = current.len();
                        current.retain(|source| Some(&source.path) != error.path.as_ref());
                        diagnostics.push(RepairDiagnostic {
                            kind: RepairKind::InvalidResource,
                            path: error.path.clone().unwrap_or_else(|| directory.clone()),
                            message: error.to_string(),
                            repaired: false,
                        });
                        if current.len() == before {
                            current.clear();
                            break;
                        }
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        if code != DEFAULT_LANGUAGE {
            let english_contracts = resource::validate(&english, None, true)?;
            let current_patterns = resource::validate(&current, None, false)?;
            let missing: Vec<_> = english_contracts
                .keys()
                .filter(|id| !id.starts_with('-') && !current_patterns.contains_key(*id))
                .collect();
            if !missing.is_empty() {
                diagnostics.push(RepairDiagnostic {
                    kind: RepairKind::MissingTranslations,
                    path: root.join("locales").join(&code),
                    message: format!(
                        "{} messages fall back to English; examples: {}",
                        missing.len(),
                        missing
                            .iter()
                            .take(8)
                            .map(|id| id.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    repaired: false,
                });
            }
        }
        Self::from_sources(code, generation, current, english, embedded)
    }

    fn from_sources(
        code: String,
        generation: u64,
        current_sources: Vec<Source>,
        english_sources: Vec<Source>,
        embedded_sources: Vec<Source>,
    ) -> Result<Self, LanguageError> {
        let emergency_sources = [Source {
            path: "<emergency>".into(),
            text: include_str!("emergency.ftl").to_owned(),
        }];
        let mut resources = HashMap::new();
        let embedded = make_bundle(DEFAULT_LANGUAGE, &embedded_sources, &[], &mut resources)?;
        let english = if english_sources.is_empty()
            || english_sources
                .iter()
                .map(|source| &source.text)
                .eq(embedded_sources.iter().map(|source| &source.text))
        {
            embedded.clone()
        } else {
            make_bundle(
                DEFAULT_LANGUAGE,
                &embedded_sources,
                &english_sources,
                &mut resources,
            )?
        };
        let current = make_bundle(&code, &current_sources, &[], &mut resources)?;
        let emergency = make_bundle(DEFAULT_LANGUAGE, &emergency_sources, &[], &mut resources)?;
        drop(resources);
        Ok(Self {
            code,
            generation,
            current,
            english,
            embedded,
            emergency,
            current_sources,
            english_sources,
            embedded_sources,
        })
    }

    /// Format current → disk English → embedded English. Resolver errors trigger the next tier.
    /// An unknown ID remains visible as `[id]` rather than leaking a partially formatted pattern.
    pub fn render(&self, message: &LocalizedMessage) -> String {
        self.render_at_depth(message, 0)
    }

    fn render_at_depth(&self, message: &LocalizedMessage, depth: usize) -> String {
        if depth >= 32 {
            let emergency = self
                .emergency
                .get_message("i18n-unavailable")
                .and_then(|message| message.value())
                .expect("static emergency message exists");
            return self
                .emergency
                .format_pattern(emergency, None, &mut Vec::new())
                .into_owned();
        }
        let mut args = FluentArgs::new();
        for (name, value) in &message.args {
            match value {
                MessageArg::String(value) => args.set(name, value.as_str()),
                MessageArg::Integer(value) => args.set(name, *value),
                MessageArg::Message(value) => {
                    args.set(name, self.render_at_depth(value, depth + 1))
                }
            }
        }
        for bundle in [
            &self.current,
            &self.english,
            &self.embedded,
            &self.emergency,
        ] {
            let (id, attribute) = message
                .id
                .split_once('.')
                .map_or((message.id.as_str(), None), |(id, attribute)| {
                    (id, Some(attribute))
                });
            let Some(entry) = bundle.get_message(id) else {
                continue;
            };
            let pattern = match attribute {
                Some(attribute) => entry
                    .get_attribute(attribute)
                    .map(|attribute| attribute.value()),
                None => entry.value(),
            };
            let Some(pattern) = pattern else {
                continue;
            };
            let mut errors = Vec::new();
            let rendered = bundle.format_pattern(pattern, Some(&args), &mut errors);
            if errors.is_empty() {
                return rendered.into_owned();
            }
        }
        format!("[{}]", message.id)
    }

    pub fn render_text(&self, text: &LocalizedText) -> String {
        match text {
            LocalizedText::Message(message) => self.render(message),
            LocalizedText::Raw(raw) => raw.clone(),
        }
    }
}

fn embedded_sources() -> Vec<Source> {
    sources_from_files(EMBEDDED_FILES)
}

fn memory_sources(tier: &str, texts: impl IntoIterator<Item = String>) -> Vec<Source> {
    texts
        .into_iter()
        .enumerate()
        .map(|(index, text)| Source {
            path: PathBuf::from(format!("<memory>/{tier}/{index}.ftl")),
            text,
        })
        .collect()
}

fn sources_from_files(files: &[(&str, &str)]) -> Vec<Source> {
    files
        .iter()
        .map(|(path, text)| Source {
            path: PathBuf::from(path),
            text: (*text).to_owned(),
        })
        .collect()
}

fn make_bundle<'a>(
    code: &str,
    base: &'a [Source],
    overrides: &'a [Source],
    resources: &mut HashMap<&'a str, Arc<FluentResource>>,
) -> Result<Arc<Bundle>, LanguageError> {
    let language = code.parse().map_err(|_| {
        LanguageError::new(
            LanguageErrorKind::UnknownLanguage,
            None,
            format!("Invalid language code: {code}"),
        )
    })?;
    let mut bundle = Bundle::new_concurrent(vec![language]);
    bundle.set_use_isolating(false);
    bundle.add_builtins().expect("new bundle has no functions");
    for (sources, override_entries) in [(base, false), (overrides, true)] {
        for source in sources {
            let resource = if let Some(resource) = resources.get(source.text.as_str()) {
                resource.clone()
            } else {
                let resource = Arc::new(FluentResource::try_new(source.text.clone()).map_err(
                    |(_, errors)| {
                        LanguageError::new(
                            LanguageErrorKind::Syntax,
                            Some(source.path.clone()),
                            format!("Invalid Fluent syntax: {errors:?}"),
                        )
                    },
                )?);
                resources.insert(source.text.as_str(), resource.clone());
                resource
            };
            if override_entries {
                bundle.add_resource_overriding(resource);
            } else {
                bundle.add_resource(resource).map_err(|errors| {
                    LanguageError::new(
                        LanguageErrorKind::Duplicate,
                        Some(source.path.clone()),
                        format!("Duplicate Fluent entries: {errors:?}"),
                    )
                })?;
            }
        }
    }
    Ok(Arc::new(bundle))
}

#[cfg(test)]
#[path = "../tests/unit/snapshot.rs"]
mod tests;

fn diagnostic_write(
    path: &Path,
    text: &str,
    kind: RepairKind,
    diagnostics: &mut Vec<RepairDiagnostic>,
) {
    match atomic_write(path, text) {
        Ok(()) => diagnostics.push(RepairDiagnostic {
            kind,
            path: path.to_owned(),
            message: format!("Restored language resource: {}", path.display()),
            repaired: true,
        }),
        Err(error) => {
            diagnostics.push(RepairDiagnostic {
                kind,
                path: path.to_owned(),
                message: "Language resource restored in memory".to_owned(),
                repaired: false,
            });
            diagnostics.push(RepairDiagnostic {
                kind: RepairKind::WriteFailed,
                path: path.to_owned(),
                message: error.to_string(),
                repaired: false,
            });
        }
    }
}

fn repair_locale(
    root: &Path,
    code: &str,
    embedded_manifest: &str,
    embedded: &[Source],
    diagnostics: &mut Vec<RepairDiagnostic>,
) -> Vec<Source> {
    let directory = root.join("locales").join(code);
    let manifest = directory.join("manifest.toml");
    if fs::read_to_string(&manifest)
        .ok()
        .and_then(|source| parse_manifest(&source, code, &manifest).ok())
        .is_none()
    {
        diagnostic_write(
            &manifest,
            embedded_manifest,
            RepairKind::InvalidManifest,
            diagnostics,
        );
    }
    let (mut sources, errors) = resource::read_sources_tolerant(&directory);
    // The build validates both bundled packs. Compare names and contents so edits, additions,
    // and missing files still go through the normal repair path on every reload.
    if errors.is_empty()
        && sources.len() == embedded.len()
        && sources.iter().zip(embedded).all(|(source, default)| {
            source.path == directory.join(&default.path) && source.text == default.text
        })
    {
        return sources;
    }
    diagnostics.extend(errors.into_iter().map(|error| RepairDiagnostic {
        kind: RepairKind::InvalidResource,
        path: error.path.unwrap_or_else(|| directory.clone()),
        message: error.message,
        repaired: false,
    }));
    // Individually corrupt files cannot contribute IDs when finding missing defaults.
    let mut known: BTreeSet<String> = sources
        .iter()
        .filter(|source| resource::validate(std::slice::from_ref(source), None, false).is_ok())
        .flat_map(|source| resource::identifiers(std::slice::from_ref(source)))
        .collect();
    for default in embedded {
        let path = directory.join(&default.path);
        let index = sources.iter().position(|source| source.path == path);
        let existing = index.map(|index| sources[index].clone()).or_else(|| {
            fs::read_to_string(&path).ok().map(|text| Source {
                path: path.clone(),
                text,
            })
        });
        let (text, kind) = match existing {
            Some(source) => match resource::append_missing(&source, default, &known) {
                Ok(None) => {
                    if index.is_none() {
                        sources.push(source);
                    }
                    continue;
                }
                Ok(Some(text)) => (text, RepairKind::MissingMessages),
                Err(_) => (default.text.clone(), RepairKind::CorruptFile),
            },
            None => {
                // Entries moved into another healthy file must not be duplicated by repair.
                let empty = Source {
                    path: path.clone(),
                    text: String::new(),
                };
                let text = resource::append_missing(&empty, default, &known)
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                (
                    text,
                    if path.exists() {
                        RepairKind::CorruptFile
                    } else {
                        RepairKind::MissingFile
                    },
                )
            }
        };
        diagnostic_write(&path, &text, kind, diagnostics);
        let source = Source { path, text };
        known.extend(resource::identifiers(std::slice::from_ref(&source)));
        if let Some(index) = index {
            sources[index] = source;
        } else {
            sources.push(source);
        }
    }
    // Repair semantic errors (references, duplicate IDs, and changed argument contracts) too.
    let budget = sources.len() + embedded.len() + 1;
    for _ in 0..budget {
        match resource::validate(&sources, Some(embedded), true) {
            Ok(_) => {
                // Ensure in-memory defaults remain complete after excluding a bad optional file.
                let known = resource::identifiers(&sources);
                for default in embedded {
                    let empty = Source {
                        path: default.path.clone(),
                        text: String::new(),
                    };
                    if let Ok(Some(text)) = resource::append_missing(&empty, default, &known) {
                        sources.push(Source {
                            path: PathBuf::from("<embedded>").join(&default.path),
                            text,
                        });
                    }
                }
                sources.sort_by(|a, b| a.path.cmp(&b.path));
                return sources;
            }
            Err(error) => {
                let index = sources
                    .iter()
                    .position(|source| Some(&source.path) == error.path.as_ref());
                let Some(index) = index else {
                    break;
                };
                let path = sources[index].path.clone();
                let default = embedded
                    .iter()
                    .find(|default| directory.join(&default.path) == path);
                if let Some(default) = default.filter(|default| default.text != sources[index].text)
                {
                    diagnostic_write(&path, &default.text, RepairKind::CorruptFile, diagnostics);
                    sources[index].text = default.text.clone();
                } else {
                    // Custom translation files are validated against the loaded English
                    // catalog by the caller, using its strict/startup policy.
                    if code != DEFAULT_LANGUAGE {
                        return sources;
                    }
                    diagnostics.push(RepairDiagnostic {
                        kind: RepairKind::InvalidResource,
                        path,
                        message: error.to_string(),
                        repaired: false,
                    });
                    sources.remove(index);
                }
            }
        }
    }
    diagnostics.push(RepairDiagnostic {
        kind: RepairKind::StartupFallback,
        path: directory,
        message: format!("{code} validation failed; using embedded defaults in memory"),
        repaired: false,
    });
    embedded.to_vec()
}

fn atomic_write(path: &Path, text: &str) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("Missing parent directory"))?;
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(
        ".i18n-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| {
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
