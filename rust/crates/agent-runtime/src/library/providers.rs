//! An agent's model, model providers and profiles (`agentProviders.*`).
//!
//! A plugin that declares `configuration.providers` reads them from the
//! agent's declared files with its `read` function and changes one thing at
//! a time with its `edit` function, on a staged copy Core checks, exactly as
//! MCP servers and hooks change. Core knows no agent, variable or file
//! layout: every name comes from the plugin's answer.
//!
//! Privacy rules Core enforces on every answer and change:
//!
//! - Secret values never pass. A provider's key, headers and query
//!   parameters are reported by name only, and the answer has no field that
//!   could carry a value: an unknown field refuses the whole answer.
//! - An endpoint URL with a user, a password, a query or a fragment is
//!   refused, in an answer and in a change.
//! - Names, text and lists have upper limits.
//! - Only a request the user started changes anything, and only operations
//!   the manifest declares.

use super::{
    agent_paths, backend_unavailable, check_name, configurable_agent, files_param, path_text,
    refusal, require_user, with_staged, Check, Library, FUNCTION_TIMEOUT,
};
use crate::backend::BackendLink;
use crate::catalog::CatalogAgent;
use crate::{log, Runtime};
use lithe_plugin_agents::{ConfigurationDeclaration, ProvidersDeclaration, PROVIDER_OPERATIONS};
use lithe_protocol::{CoreError, ErrorCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

const READ_FORMAT: &str = "litheAgentProviders";
const EDIT_FORMAT: &str = "litheAgentProvidersEdit";

const MAX_PROVIDERS: usize = 64;
const MAX_PROFILES: usize = 64;
const MAX_NAMES: usize = 64;
const MAX_ID_BYTES: usize = 128;
const MAX_TOKEN_BYTES: usize = 64;
const MAX_URL_BYTES: usize = 2048;
const MAX_PATH_BYTES: usize = 4096;

// ---------------------------------------------------------------------------
// What a plugin reports.

/// The configuration layer a value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Layer {
    /// The user's configuration file.
    User,
    /// A profile, named by `profile`.
    Profile,
    /// The CLI's own default.
    Default,
    /// An environment variable, named by `variable`.
    Environment,
}

/// Where a value comes from. `file` is a declared file's ID, to which Core
/// adds the `path` it resolved; `path` is an absolute path the plugin found
/// itself, shown as the plugin wrote it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Source {
    layer: Layer,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    variable: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    profile: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CurrentModel {
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<Source>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CurrentProvider {
    id: String,
    /// The provider's display name; Core fills it from `providers` when the
    /// plugin leaves it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<Source>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CurrentProfile {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<Source>,
}

/// One model provider. Its key, headers and query parameters are names only.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Provider {
    id: String,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_url: Option<String>,
    /// The wire protocol, as the CLI names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    protocol: Option<String>,
    /// The environment variable the key is read from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key_variable: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    header_names: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    query_parameter_names: Vec<String>,
    /// Absent when the CLI has no on/off switch for providers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
    /// Built into the CLI: shown, never changed or removed.
    #[serde(default)]
    built_in: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<Source>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Profile {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<Source>,
}

/// Who is signed in, as one label the plugin chose. Plugins never read
/// credential files or the keychain to find it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Account {
    label: String,
}

/// The declared file a plugin changes for each kind of change.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProviderTargets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    providers: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    profile: Option<String>,
}

/// The answer of a providers `read` function.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProvidersSnapshot {
    #[serde(skip_serializing)]
    format: String,
    #[serde(skip_serializing)]
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cli_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<CurrentModel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider: Option<CurrentProvider>,
    #[serde(default)]
    providers: Vec<Provider>,
    #[serde(default)]
    profiles: Vec<Profile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    profile: Option<CurrentProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account: Option<Account>,
    /// Other environment variables the CLI reads, by name only.
    #[serde(default)]
    environment_names: Vec<String>,
    #[serde(default)]
    targets: ProviderTargets,
}

/// The answer of a providers `edit` function.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProvidersEditAnswer {
    format: String,
    version: u32,
    changed: bool,
}

// ---------------------------------------------------------------------------
// Checks.

/// A provider ID: ASCII letters, digits, `-`, `_` and `.`, 1 to 128 bytes.
fn is_provider_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_BYTES
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// A protocol or CLI version as the CLI names it: ASCII letters, digits,
/// `-`, `_`, `.` and `+`, 1 to 64 bytes.
fn is_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= MAX_TOKEN_BYTES
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
}

/// An environment variable name: an ASCII letter or `_`, then ASCII
/// letters, digits and `_`, at most 128 bytes.
fn is_environment_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.len() <= MAX_ID_BYTES
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A header or query parameter name: ASCII letters, digits, `-`, `_` and
/// `.`, 1 to 128 bytes.
fn is_parameter_name(name: &str) -> bool {
    is_provider_id(name)
}

/// An endpoint URL: `http` or `https`, a host, no user or password, no query
/// and no fragment, no space or control character, at most 2048 bytes.
fn is_endpoint(url: &str) -> bool {
    if url.len() > MAX_URL_BYTES
        || url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '?' || c == '#')
    {
        return false;
    }
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or_default();
    let host = authority.strip_prefix('[').map_or_else(
        || authority.split(':').next().unwrap_or_default(),
        |v6| v6.split(']').next().unwrap_or_default(),
    );
    !authority.contains('@') && !host.is_empty()
}

fn check_names(names: &[String], field: &str, valid: fn(&str) -> bool) -> Check {
    if names.len() > MAX_NAMES {
        return Err(field.to_string());
    }
    let mut seen = BTreeSet::new();
    for (index, name) in names.iter().enumerate() {
        if !valid(name) || !seen.insert(name.as_str()) {
            return Err(format!("{field}[{index}]"));
        }
    }
    Ok(())
}

impl Source {
    fn check(&self, field: &str, file_ids: &BTreeSet<&str>) -> Check {
        let invalid = |name: &str| Err(format!("{field}.{name}"));
        if self.file.is_some() && self.path.is_some() {
            return invalid("path");
        }
        if self
            .file
            .as_deref()
            .is_some_and(|id| !file_ids.contains(id))
        {
            return invalid("file");
        }
        if self.path.as_deref().is_some_and(|path| {
            path.len() > MAX_PATH_BYTES
                || path.chars().any(char::is_control)
                || !Path::new(path).is_absolute()
        }) {
            return invalid("path");
        }
        match (&self.layer, &self.variable) {
            (Layer::Environment, Some(name)) if is_environment_name(name) => {}
            (Layer::Environment, _) => return invalid("variable"),
            (_, Some(_)) => return invalid("variable"),
            (_, None) => {}
        }
        match (&self.layer, &self.profile) {
            (Layer::Profile, Some(name)) => check_name(name, &format!("{field}.profile")),
            (Layer::Profile, None) | (_, Some(_)) => invalid("profile"),
            (_, None) => Ok(()),
        }
    }
}

fn check_source(source: Option<&Source>, field: &str, file_ids: &BTreeSet<&str>) -> Check {
    source.map_or(Ok(()), |source| source.check(field, file_ids))
}

/// The fields a provider and a change's provider share.
fn check_provider_fields(
    field: &str,
    id: &str,
    name: &str,
    base_url: Option<&str>,
    protocol: Option<&str>,
    key_variable: Option<&str>,
) -> Check {
    if !is_provider_id(id) {
        return Err(format!("{field}.id"));
    }
    check_name(name, &format!("{field}.name"))?;
    if base_url.is_some_and(|url| !is_endpoint(url)) {
        return Err(format!("{field}.baseUrl"));
    }
    if protocol.is_some_and(|protocol| !is_token(protocol)) {
        return Err(format!("{field}.protocol"));
    }
    if key_variable.is_some_and(|name| !is_environment_name(name)) {
        return Err(format!("{field}.keyVariable"));
    }
    Ok(())
}

impl ProvidersSnapshot {
    fn check(&self, file_ids: &BTreeSet<&str>) -> Check {
        if self.format != READ_FORMAT || self.version != 0 {
            return Err("format".into());
        }
        if self.cli_version.as_deref().is_some_and(|v| !is_token(v)) {
            return Err("cliVersion".into());
        }
        if let Some(model) = &self.model {
            check_name(&model.id, "model.id")?;
            check_source(model.source.as_ref(), "model.source", file_ids)?;
        }
        if let Some(provider) = &self.provider {
            if !is_provider_id(&provider.id) {
                return Err("provider.id".into());
            }
            if let Some(name) = &provider.name {
                check_name(name, "provider.name")?;
            }
            check_source(provider.source.as_ref(), "provider.source", file_ids)?;
        }
        if self.providers.len() > MAX_PROVIDERS {
            return Err("providers".into());
        }
        let mut ids = BTreeSet::new();
        for (index, provider) in self.providers.iter().enumerate() {
            let field = format!("providers[{index}]");
            check_provider_fields(
                &field,
                &provider.id,
                &provider.name,
                provider.base_url.as_deref(),
                provider.protocol.as_deref(),
                provider.key_variable.as_deref(),
            )?;
            if !ids.insert(provider.id.as_str()) {
                return Err(format!("{field}.id"));
            }
            check_names(
                &provider.header_names,
                &format!("{field}.headerNames"),
                is_parameter_name,
            )?;
            check_names(
                &provider.query_parameter_names,
                &format!("{field}.queryParameterNames"),
                is_parameter_name,
            )?;
            check_source(
                provider.source.as_ref(),
                &format!("{field}.source"),
                file_ids,
            )?;
        }
        if self.profiles.len() > MAX_PROFILES {
            return Err("profiles".into());
        }
        let mut names = BTreeSet::new();
        for (index, profile) in self.profiles.iter().enumerate() {
            let field = format!("profiles[{index}]");
            check_name(&profile.name, &format!("{field}.name"))?;
            if !names.insert(profile.name.as_str()) {
                return Err(format!("{field}.name"));
            }
            if let Some(model) = &profile.model {
                check_name(model, &format!("{field}.model"))?;
            }
            if profile
                .provider
                .as_deref()
                .is_some_and(|id| !is_provider_id(id))
            {
                return Err(format!("{field}.provider"));
            }
            check_source(
                profile.source.as_ref(),
                &format!("{field}.source"),
                file_ids,
            )?;
        }
        if let Some(profile) = &self.profile {
            check_name(&profile.name, "profile.name")?;
            check_source(profile.source.as_ref(), "profile.source", file_ids)?;
        }
        if let Some(account) = &self.account {
            check_name(&account.label, "account.label")?;
        }
        check_names(
            &self.environment_names,
            "environmentNames",
            is_environment_name,
        )?;
        for (field, target) in [
            ("targets.providers", &self.targets.providers),
            ("targets.model", &self.targets.model),
            ("targets.provider", &self.targets.provider),
            ("targets.profile", &self.targets.profile),
        ] {
            if target.as_deref().is_some_and(|id| !file_ids.contains(id)) {
                return Err(field.into());
            }
        }
        Ok(())
    }

    fn find(&self, id: &str) -> Option<&Provider> {
        self.providers.iter().find(|provider| provider.id == id)
    }
}

// ---------------------------------------------------------------------------
// Changes.

/// A provider as a change gives it: no headers or query parameters, which
/// the plugin keeps as they are.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProviderInput {
    id: String,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    protocol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key_variable: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
}

impl ProviderInput {
    /// Whether `provider` holds what this input asks for.
    fn is_in(&self, provider: &Provider) -> bool {
        provider.id == self.id
            && provider.name == self.name
            && provider.base_url == self.base_url
            && provider.protocol == self.protocol
            && provider.key_variable == self.key_variable
            && self
                .enabled
                .is_none_or(|enabled| provider.enabled == Some(enabled))
    }
}

/// One change, by its `op`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
enum ProviderChange {
    AddProvider { provider: ProviderInput },
    UpdateProvider { provider: ProviderInput },
    RemoveProvider { id: String },
    SetProviderEnabled { id: String, enabled: bool },
    SetModel { model: String },
    SetProvider { id: String },
    SetProfile { name: String },
}

/// The file a change goes to.
#[derive(Debug, Clone, Copy)]
enum Target {
    Providers,
    Model,
    Provider,
    Profile,
}

impl ProviderChange {
    fn target(&self) -> Target {
        match self {
            Self::AddProvider { .. }
            | Self::UpdateProvider { .. }
            | Self::RemoveProvider { .. }
            | Self::SetProviderEnabled { .. } => Target::Providers,
            Self::SetModel { .. } => Target::Model,
            Self::SetProvider { .. } => Target::Provider,
            Self::SetProfile { .. } => Target::Profile,
        }
    }

    /// Checks the change's own fields; a bad endpoint has its own code.
    fn check(&self) -> Result<(), CoreError> {
        let fields = match self {
            Self::AddProvider { provider } | Self::UpdateProvider { provider } => {
                if provider
                    .base_url
                    .as_deref()
                    .is_some_and(|url| !is_endpoint(url))
                {
                    return Err(refusal(
                        ErrorCode::InvalidRequest,
                        "agentProviders.invalidEndpoint",
                        "An endpoint is an http or https URL without a user, password, query or fragment.",
                    ));
                }
                check_provider_fields(
                    "provider",
                    &provider.id,
                    &provider.name,
                    None,
                    provider.protocol.as_deref(),
                    provider.key_variable.as_deref(),
                )
            }
            Self::RemoveProvider { id }
            | Self::SetProviderEnabled { id, .. }
            | Self::SetProvider { id } => {
                if is_provider_id(id) {
                    Ok(())
                } else {
                    Err("id".into())
                }
            }
            Self::SetModel { model } => check_name(model, "model"),
            Self::SetProfile { name } => check_name(name, "name"),
        };
        fields.map_err(|field| invalid_change(&format!("The change's {field} is invalid.")))
    }

    /// Refuses a change the current snapshot rules out, before the plugin
    /// is asked.
    fn check_against(&self, snapshot: &ProvidersSnapshot) -> Result<(), CoreError> {
        let unknown_provider = || {
            refusal(
                ErrorCode::EntryNotFound,
                "agentProviders.unknownProvider",
                "The agent has no provider with this ID.",
            )
        };
        let changeable = |id: &str| -> Result<&Provider, CoreError> {
            let provider = snapshot.find(id).ok_or_else(unknown_provider)?;
            if provider.built_in {
                return Err(refusal(
                    ErrorCode::NotSupported,
                    "agentProviders.builtInProvider",
                    "A provider built into the CLI cannot be changed or removed.",
                ));
            }
            Ok(provider)
        };
        // A value an environment variable sets would hide the file's.
        let overridden = |source: Option<&Source>| {
            if source.is_some_and(|source| source.layer == Layer::Environment) {
                Err(refusal(
                    ErrorCode::NotSupported,
                    "agentProviders.overridden",
                    "An environment variable sets this, so changing the file would not take effect.",
                ))
            } else {
                Ok(())
            }
        };
        match self {
            Self::AddProvider { provider } => {
                if snapshot.find(&provider.id).is_some() {
                    return Err(refusal(
                        ErrorCode::InvalidRequest,
                        "agentProviders.providerExists",
                        "The agent already has a provider with this ID.",
                    ));
                }
            }
            Self::UpdateProvider { provider } => {
                changeable(&provider.id)?;
            }
            Self::RemoveProvider { id } => {
                changeable(id)?;
            }
            Self::SetProviderEnabled { id, .. } => {
                if changeable(id)?.enabled.is_none() {
                    return Err(refusal(
                        ErrorCode::NotSupported,
                        "agentProviders.noEnabledState",
                        "The CLI has no on/off switch for this provider.",
                    ));
                }
            }
            Self::SetModel { .. } => {
                overridden(snapshot.model.as_ref().and_then(|m| m.source.as_ref()))?;
            }
            Self::SetProvider { id } => {
                snapshot.find(id).ok_or_else(unknown_provider)?;
                overridden(snapshot.provider.as_ref().and_then(|p| p.source.as_ref()))?;
            }
            Self::SetProfile { name } => {
                if !snapshot
                    .profiles
                    .iter()
                    .any(|profile| profile.name == *name)
                {
                    return Err(refusal(
                        ErrorCode::EntryNotFound,
                        "agentProviders.unknownProfile",
                        "The agent has no profile with this name.",
                    ));
                }
                overridden(snapshot.profile.as_ref().and_then(|p| p.source.as_ref()))?;
            }
        }
        Ok(())
    }

    /// Whether a re-read staged copy holds the change.
    fn shows_in(&self, snapshot: &ProvidersSnapshot) -> bool {
        match self {
            Self::AddProvider { provider } | Self::UpdateProvider { provider } => snapshot
                .find(&provider.id)
                .is_some_and(|found| provider.is_in(found)),
            Self::RemoveProvider { id } => snapshot.find(id).is_none(),
            Self::SetProviderEnabled { id, enabled } => snapshot
                .find(id)
                .is_some_and(|found| found.enabled == Some(*enabled)),
            Self::SetModel { model } => snapshot.model.as_ref().is_some_and(|m| m.id == *model),
            Self::SetProvider { id } => snapshot.provider.as_ref().is_some_and(|p| p.id == *id),
            Self::SetProfile { name } => snapshot.profile.as_ref().is_some_and(|p| p.name == *name),
        }
    }
}

fn invalid_change(message: &str) -> CoreError {
    refusal(
        ErrorCode::InvalidRequest,
        "agentProviders.invalidChange",
        message,
    )
}

// ---------------------------------------------------------------------------
// Plugin calls.

/// The declared providers of a configurable agent.
fn declaration(agent: &CatalogAgent) -> Option<(&ConfigurationDeclaration, &ProvidersDeclaration)> {
    let configuration = agent.agent.configuration.as_ref()?;
    Some((configuration, configuration.providers.as_ref()?))
}

fn not_declared() -> CoreError {
    refusal(
        ErrorCode::EntryNotFound,
        "agentProviders.notDeclared",
        "The agent plugin does not report this agent's models and providers.",
    )
}

fn read_providers(
    link: &dyn BackendLink,
    agent: &CatalogAgent,
    configuration: &ConfigurationDeclaration,
    declared: &ProvidersDeclaration,
    files: &[(String, PathBuf)],
) -> Result<ProvidersSnapshot, CoreError> {
    let function = declared.read.as_str();
    let backend = link
        .session_for(&agent.plugin_id, function, None)
        .ok_or_else(backend_unavailable)?;
    let params = json!({ "agentID": agent.agent.id, "files": files_param(files) });
    let answer = link
        .call(
            &backend,
            &agent.plugin_id,
            function,
            params,
            FUNCTION_TIMEOUT,
        )
        .map_err(|_| {
            refusal(
                ErrorCode::ProcessFailed,
                "agentProviders.readFailed",
                "The agent plugin could not report the agent's models and providers.",
            )
        })?;
    let invalid = || {
        refusal(
            ErrorCode::ParseFailed,
            "agentProviders.invalidSnapshot",
            "The agent plugin returned invalid models or providers.",
        )
    };
    let snapshot: ProvidersSnapshot = serde_json::from_value(answer).map_err(|_| invalid())?;
    let ids: BTreeSet<&str> = configuration.files.iter().map(|f| f.id.as_str()).collect();
    snapshot.check(&ids).map_err(|_| invalid())?;
    Ok(snapshot)
}

/// The snapshot as the host sees it: each `source.file` gains the `path`
/// Core resolved for it, and the current provider its name.
fn snapshot_view(snapshot: &ProvidersSnapshot, files: &[(String, PathBuf)]) -> Value {
    fn add_path(value: &mut Value, files: &[(String, PathBuf)]) {
        match value {
            Value::Object(map) => {
                if let Some(Value::Object(source)) = map.get_mut("source") {
                    let path = source
                        .get("file")
                        .and_then(Value::as_str)
                        .and_then(|id| files.iter().find(|(file, _)| file == id))
                        .map(|(_, path)| path_text(path));
                    if let Some(path) = path {
                        source.insert("path".into(), json!(path));
                    }
                }
                for (key, child) in map.iter_mut() {
                    if key != "source" {
                        add_path(child, files);
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| add_path(item, files)),
            _ => {}
        }
    }
    let mut view = json!(snapshot);
    add_path(&mut view, files);
    if let Some(current) = &snapshot.provider {
        if current.name.is_none() {
            if let Some(found) = snapshot.find(&current.id) {
                view["provider"]["name"] = json!(found.name);
            }
        }
    }
    view
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

// ---------------------------------------------------------------------------
// Commands.

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReadRequest {
    #[serde(default)]
    agent: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ApplyRequest {
    agent: String,
    change: Value,
}

impl Library {
    /// `agentProviders.read`: each agent that declares providers (or the one
    /// `agent` names) with its model, providers, profiles and account label.
    pub fn read_providers(&self, runtime: &Runtime, payload: Value) -> Result<Value, CoreError> {
        let request: ReadRequest = crate::decode(payload)?;
        let started = Instant::now();
        let config = self.config()?;
        let agents = match &request.agent {
            Some(key) => {
                let agent = configurable_agent(runtime, key)?;
                declaration(&agent).ok_or_else(not_declared)?;
                vec![agent]
            }
            None => runtime
                .catalog
                .configurable()
                .into_iter()
                .filter(|agent| declaration(agent).is_some())
                .collect(),
        };
        let mut failed = 0u64;
        let entries: Vec<Value> = agents
            .iter()
            .map(|agent| {
                let (configuration, declared) = declaration(agent).expect("filtered above");
                let mut entry = json!({
                    "agent": agent.record_key(),
                    "pluginID": agent.plugin_id,
                    "agentID": agent.agent.id,
                    "displayName": agent.agent.display_name,
                    "mayConfigure": agent.may_configure,
                    "operations": declared.operations,
                });
                if !agent.may_configure {
                    return entry;
                }
                let paths = agent_paths(&config, configuration);
                entry["files"] = json!(files_param(&paths.files));
                match read_providers(&*runtime.link, agent, configuration, declared, &paths.files) {
                    Ok(snapshot) => {
                        let view = snapshot_view(&snapshot, &paths.files);
                        if let (Value::Object(entry), Value::Object(view)) = (&mut entry, view) {
                            entry.extend(view);
                        }
                    }
                    Err(error) => {
                        failed += 1;
                        let reason = error
                            .details
                            .as_deref()
                            .unwrap_or("agentProviders.readFailed");
                        log(
                            "agent.providers.read_failed",
                            [
                                ("plugin", json!(agent.plugin_id)),
                                ("agent", json!(agent.agent.id)),
                                ("reason", json!(reason)),
                            ],
                        );
                        entry["readError"] = json!(reason);
                    }
                }
                entry
            })
            .collect();
        log(
            "agent.providers.read_finished",
            [
                ("agents", json!(entries.len())),
                ("failed", json!(failed)),
                ("duration_ms", json!(elapsed_ms(started))),
            ],
        );
        Ok(json!({ "agents": entries }))
    }

    /// `agentProviders.apply`: one declared change to one agent's model,
    /// providers or profile.
    pub fn apply_providers(&self, runtime: &Runtime, payload: Value) -> Result<Value, CoreError> {
        require_user()?;
        let request: ApplyRequest = crate::decode(payload)?;
        let started = Instant::now();
        let agent = configurable_agent(runtime, &request.agent)?;
        let op = request
            .change
            .get("op")
            .and_then(Value::as_str)
            .filter(|op| PROVIDER_OPERATIONS.contains(op))
            .unwrap_or("invalid")
            .to_string();
        let outcome = self.apply_providers_checked(runtime, &agent, &op, request.change);
        match &outcome {
            Ok(changed) => log(
                "agent.providers.change_applied",
                [
                    ("plugin", json!(agent.plugin_id)),
                    ("agent", json!(agent.agent.id)),
                    ("change", json!(op)),
                    ("changed", json!(changed)),
                    ("duration_ms", json!(elapsed_ms(started))),
                ],
            ),
            Err(error) => log(
                "agent.providers.change_failed",
                [
                    ("plugin", json!(agent.plugin_id)),
                    ("agent", json!(agent.agent.id)),
                    ("change", json!(op)),
                    (
                        "reason",
                        json!(error
                            .details
                            .as_deref()
                            .unwrap_or("agentProviders.applyFailed")),
                    ),
                ],
            ),
        }
        outcome.map(|changed| json!({ "changed": changed }))
    }

    fn apply_providers_checked(
        &self,
        runtime: &Runtime,
        agent: &CatalogAgent,
        op: &str,
        change: Value,
    ) -> Result<bool, CoreError> {
        let (configuration, declared) = declaration(agent).ok_or_else(not_declared)?;
        if op == "invalid" {
            return Err(invalid_change(
                "A change's op is one of addProvider, updateProvider, removeProvider, setProviderEnabled, setModel, setProvider or setProfile.",
            ));
        }
        let Some(edit) = declared
            .edit
            .as_deref()
            .filter(|_| declared.operations.iter().any(|declared| declared == op))
        else {
            return Err(refusal(
                ErrorCode::NotSupported,
                "agentProviders.unsupportedOperation",
                "The agent plugin does not declare this change.",
            ));
        };
        let change: ProviderChange = serde_json::from_value(change)
            .map_err(|_| invalid_change("The change does not have the fields its op takes."))?;
        change.check()?;

        let config = self.config()?;
        let paths = agent_paths(&config, configuration);
        let link = &*runtime.link;
        let snapshot = read_providers(link, agent, configuration, declared, &paths.files)?;
        change.check_against(&snapshot)?;
        let target = match change.target() {
            Target::Providers => snapshot.targets.providers.as_deref(),
            Target::Model => snapshot.targets.model.as_deref(),
            Target::Provider => snapshot.targets.provider.as_deref(),
            Target::Profile => snapshot.targets.profile.as_deref(),
        };
        let Some((target_id, target_path)) = target
            .and_then(|id| paths.files.iter().find(|(file, _)| file == id))
            .cloned()
        else {
            return Err(refusal(
                ErrorCode::NotSupported,
                "agentProviders.noTarget",
                "The agent keeps no editable file for this change.",
            ));
        };

        let edit_file = |staging: &Path, exists: bool| -> Result<bool, CoreError> {
            let backend = link
                .session_for(&agent.plugin_id, edit, None)
                .ok_or_else(backend_unavailable)?;
            let params = json!({
                "agentID": agent.agent.id,
                "file": { "id": target_id, "staging": path_text(staging), "exists": exists },
                "change": change,
            });
            let answer = link
                .call(&backend, &agent.plugin_id, edit, params, FUNCTION_TIMEOUT)
                .map_err(|_| {
                    refusal(
                        ErrorCode::ProcessFailed,
                        "agentProviders.editFailed",
                        "The agent plugin could not change the agent's models or providers.",
                    )
                })?;
            let answer: ProvidersEditAnswer = serde_json::from_value(answer)
                .ok()
                .filter(|answer: &ProvidersEditAnswer| {
                    answer.format == EDIT_FORMAT && answer.version == 0
                })
                .ok_or_else(|| {
                    refusal(
                        ErrorCode::ParseFailed,
                        "agentProviders.invalidEdit",
                        "The agent plugin returned an invalid edit answer.",
                    )
                })?;
            Ok(answer.changed)
        };
        let shows_change = |staging: &Path| -> Result<(), CoreError> {
            let staged_files = with_staged(&paths.files, &target_id, staging);
            let staged = read_providers(link, agent, configuration, declared, &staged_files)?;
            if change.shows_in(&staged) {
                Ok(())
            } else {
                Err(refusal(
                    ErrorCode::ParseFailed,
                    "agentProviders.editNotApplied",
                    "The agent plugin's edit did not make the change.",
                ))
            }
        };
        self.edit_staged(&config, &target_path, edit_file, shows_change)
    }
}

#[cfg(test)]
pub(crate) fn is_endpoint_for_test(url: &str) -> bool {
    is_endpoint(url)
}
