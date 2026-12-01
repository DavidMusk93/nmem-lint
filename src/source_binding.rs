//! Structural source identities; never consult Git, the filesystem, or the network.
use std::collections::{BTreeMap, BTreeSet};

use crate::evidence::report;
use crate::markdown::{MarkdownDocument, TableCell};
use crate::model::Violation;

const FIELDS: [&str; 5] = ["source", "repository", "path", "commit", "snapshot"];

#[derive(Clone, PartialEq, Eq)]
struct Identity {
    repository: String,
    path: String,
    commit: String,
}

enum Binding {
    Unique(Identity),
    Conflict,
    Invalid,
}

#[derive(Default)]
pub(crate) struct SourceRegistry {
    aliases: BTreeMap<String, Binding>,
    basenames: BTreeMap<String, Binding>,
    pub exempt_blocks: BTreeSet<usize>,
}

impl SourceRegistry {
    pub(crate) fn from_document(doc: &MarkdownDocument, out: &mut Vec<Violation>) -> Self {
        let mut registry = Self::default();
        for table in &doc.tables {
            let headers = table
                .headers
                .iter()
                .map(|cell| cell.text.trim().to_ascii_lowercase())
                .collect::<Vec<_>>();
            // Partial canonical registries belong to NMEM016, not excerpt spam.
            if !headers.iter().any(|h| h == "source")
                || !(headers.iter().any(|h| h == "repository")
                    || headers.iter().any(|h| h == "path") && headers.iter().any(|h| h == "commit"))
            {
                continue;
            }
            for cells in std::iter::once(&table.headers).chain(table.rows.iter().map(|r| &r.cells))
            {
                registry.exempt_blocks.extend(
                    cells
                        .iter()
                        .zip(&headers)
                        .filter(|(_, h)| FIELDS.contains(&h.as_str()))
                        .map(|(cell, _)| cell.block),
                );
            }
            let column = |name| headers.iter().position(|h| h == name);
            let columns = FIELDS.map(column);
            let valid_headers = columns[..4].iter().all(Option::is_some)
                && FIELDS
                    .iter()
                    .all(|field| headers.iter().filter(|h| h == field).count() <= 1);
            if !valid_headers || table.rows.is_empty() {
                report(
                    out,
                    "NMEM016",
                    "source binding table needs source, repository, path, commit and nonempty rows",
                    table.line,
                    &table.section,
                );
            }
            for row in &table.rows {
                let value = |index: Option<usize>| {
                    index
                        .and_then(|i| row.cells.get(i))
                        .map_or("", |cell| cell.text.trim())
                };
                let [source, repository, path, commit, snapshot] = columns.map(value);
                let aliases = [source, path, snapshot].map(citation_key);
                let identity = (valid_headers
                    && concrete_value(source)
                    && concrete_repository(repository)
                    && relative_file(path)
                    && full_commit(commit))
                .then(|| Identity {
                    repository: normalize_repository(repository),
                    path: path.to_owned(),
                    commit: commit.to_ascii_lowercase(),
                });
                if identity.is_none() {
                    report(
                        out,
                        "NMEM016",
                        "source binding row needs a concrete repository, relative file path and full 40/64 ASCII hex commit",
                        row.line,
                        &table.section,
                    );
                }
                let mut conflict = false;
                for alias in aliases.into_iter().filter(|alias| !alias.is_empty()) {
                    conflict |= insert_binding(&mut registry.aliases, alias, identity.as_ref());
                }
                if let Some(identity) = &identity {
                    insert_binding(
                        &mut registry.basenames,
                        basename(path).to_owned(),
                        Some(identity),
                    );
                }
                if conflict {
                    report(
                        out,
                        "NMEM016",
                        "conflicting source identity or explicit alias in binding row",
                        row.line,
                        &table.section,
                    );
                }
            }
        }
        registry
    }

    pub(crate) fn add_immutable_link(&mut self, file: &str) -> bool {
        let mut conflict = false;
        if let Some(identity) = immutable_identity(file) {
            for alias in [file, identity.path.as_str()] {
                conflict |= insert_binding(&mut self.aliases, alias.to_owned(), Some(&identity));
            }
            insert_binding(
                &mut self.basenames,
                basename(&identity.path).to_owned(),
                Some(&identity),
            );
        }
        conflict
    }

    pub(crate) fn check_citation(
        &self,
        file: &str,
        line: usize,
        section: &Option<String>,
        out: &mut Vec<Violation>,
    ) {
        let key = citation_key(file);
        let binding = self.aliases.get(&key).or_else(|| {
            (!key.contains('/'))
                .then(|| self.basenames.get(&key))
                .flatten()
        });
        match binding {
            Some(Binding::Unique(_) | Binding::Invalid) => {}
            // Invalid rows already carry their actionable diagnostic.
            Some(Binding::Conflict) | None => report(
                out,
                "NMEM016",
                &format!(
                    "source citation `{}` needs one unambiguous repository/path/full-commit binding",
                    diagnostic_name(file)
                ),
                line,
                section,
            ),
        }
    }
}

fn insert_binding(
    bindings: &mut BTreeMap<String, Binding>,
    alias: String,
    identity: Option<&Identity>,
) -> bool {
    use std::collections::btree_map::Entry;
    match bindings.entry(alias) {
        Entry::Vacant(entry) => {
            entry.insert(identity.map_or(Binding::Invalid, |id| Binding::Unique(id.clone())));
            false
        }
        Entry::Occupied(mut entry) => {
            let same = matches!((entry.get(), identity),
                (Binding::Unique(old), Some(new)) if old == new);
            if same {
                false
            } else {
                let conflict = identity.is_some() || !matches!(entry.get(), Binding::Invalid);
                entry.insert(if conflict {
                    Binding::Conflict
                } else {
                    Binding::Invalid
                });
                conflict
            }
        }
    }
}

pub(crate) fn citation_key(value: &str) -> String {
    // A local file URI spells the explicit absolute snapshot alias. This does
    // not remove any directory prefix or resolve paths on the filesystem.
    let value = value
        .strip_prefix("file://")
        .filter(|path| path.starts_with('/'))
        .unwrap_or(value);
    value
        .split('#')
        .next()
        .unwrap_or(value)
        .split_once(':')
        .filter(|(_, tail)| tail.starts_with(|c: char| c.is_ascii_digit()))
        .map_or_else(
            || value.split('#').next().unwrap_or(value).to_owned(),
            |(path, _)| path.to_owned(),
        )
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn full_commit(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn concrete_value(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    !value.is_empty()
        && !matches!(
            lower.as_str(),
            "-" | "..." | "todo" | "tbd" | "unknown" | "n/a" | "example" | "repo" | "repository"
        )
        && !value.contains(['<', '>', '*', '{', '}'])
}

fn normalize_repository(value: &str) -> String {
    value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"))
        .unwrap_or(value)
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .to_owned()
}

fn concrete_repository(value: &str) -> bool {
    let normalized = normalize_repository(value);
    let mut segments = normalized.split('/');
    let host = segments.next().unwrap_or("");
    let path = segments.collect::<Vec<_>>();
    host.contains('.')
        && path.len() >= 2
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'))
        && path.iter().all(|part| {
            concrete_value(part)
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        })
}

fn relative_file(path: &str) -> bool {
    !path.starts_with('/')
        && !path.ends_with('/')
        && concrete_value(path)
        && path
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && concrete_value(part))
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/'))
        && basename(path).contains('.')
}

fn immutable_identity(value: &str) -> Option<Identity> {
    let url = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"))?;
    let (host, route) = url.split_once('/')?;
    let (repo, blob) = if host == "github.com" {
        let (repo, blob) = route.split_once("/blob/")?;
        if repo.split('/').count() != 2 {
            return None;
        }
        (repo, blob)
    } else if host == "gitlab.com" || host.starts_with("gitlab.") || host.starts_with("gitlab-") {
        route.split_once("/-/blob/")?
    } else {
        return None;
    };
    let (commit, path) = blob.split_once('/')?;
    let path = path.split('#').next()?;
    let repository = format!("{host}/{repo}");
    (full_commit(commit) && relative_file(path) && concrete_repository(&repository)).then(|| {
        Identity {
            repository,
            path: path.to_owned(),
            commit: commit.to_ascii_lowercase(),
        }
    })
}

pub(crate) fn diagnostic_name(value: &str) -> &str {
    // Receipts never copy an unbounded citation into a diagnostic.
    let mut end = value.len().min(160);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

pub(crate) fn cell_value(cells: &[TableCell], column: usize) -> &str {
    cells.get(column).map_or("", |cell| cell.text.trim())
}
