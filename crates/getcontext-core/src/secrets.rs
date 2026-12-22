//! Which files usually hold passwords, tokens or private keys, by name only.
//!
//! One list for every place that would send file contents to an AI: commit and
//! pull request drafts name such a file and withhold its contents, a review
//! does the same and denies its tool reading it, and a one-click commit asks
//! first when such a file is new. The list is a safety net, not a scanner: a
//! secret inside `config.ts` is not found.

/// Names a review tool must not read, as globs on the file name. Broader than
/// [`looks_secret`] where a glob can't say more: templates are denied too.
pub const GLOBS: [&str; 43] = [
    ".env",
    ".env.*",
    ".envrc",
    "*.env",
    "*.pem",
    "*.key",
    "*.pfx",
    "*.p12",
    "*.p8",
    "*.jks",
    "*.keystore",
    "*.ppk",
    "*.kdbx",
    "id_rsa*",
    "id_dsa*",
    "id_ecdsa*",
    "id_ed25519*",
    ".npmrc",
    ".netrc",
    "_netrc",
    ".pypirc",
    ".git-credentials",
    ".pgpass",
    ".htpasswd",
    "credentials",
    "credentials.json",
    "credentials.yml",
    "credentials.yaml",
    "credentials.toml",
    "credentials.ini",
    "credentials.xml",
    "credentials.csv",
    "secrets.json",
    "secrets.yml",
    "secrets.yaml",
    "secrets.toml",
    "*.tfvars",
    "*.tfvars.json",
    "*.tfstate",
    "*.tfstate.backup",
    "service-account.json",
    "service_account.json",
    "serviceaccount.json",
];

/// Whether the file at `path` usually holds a secret. Only the file name
/// counts, in any case. `.env.example` and other templates don't.
pub fn looks_secret(path: &[u8]) -> bool {
    let name = path
        .rsplit(|byte| matches!(byte, b'/' | b'\\'))
        .next()
        .unwrap_or(path);
    let name = String::from_utf8_lossy(name).to_lowercase();
    if [".example", ".sample", ".template", ".dist", ".pub"]
        .iter()
        .any(|end| name.ends_with(end))
    {
        return false;
    }
    GLOBS.iter().any(|glob| matches(glob, &name))
}

/// `*` at the start or the end of a glob, which is all [`GLOBS`] uses.
fn matches(glob: &str, name: &str) -> bool {
    if let Some(end) = glob.strip_prefix('*') {
        name.ends_with(end)
    } else if let Some(start) = glob.strip_suffix('*') {
        // `id_rsa`, `id_rsa_work`, `id_rsa.bak`, but not `id_rsamodule.ts`.
        name.strip_prefix(start).is_some_and(|rest| {
            start.ends_with('.') || rest.is_empty() || rest.starts_with(['.', '_', '-'])
        })
    } else {
        name == glob
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_usually_hold_a_secret() {
        for path in [
            ".env",
            "server/.ENV.Local",
            ".env.production",
            ".envrc",
            "prod.env",
            "certs/Server.PEM",
            "a.key",
            "sign.pfx",
            "sign.p12",
            "id_rsa",
            ".ssh/id_ed25519",
            "id_ed25519_sk",
            "id_rsa.bak",
            ".npmrc",
            "deploy\\credentials.json",
            "credentials",
            "config/secrets.yml",
            "AuthKey_AB12.p8",
            "infra/prod.tfvars",
            "infra/terraform.tfstate",
            "service-account.json",
        ] {
            assert!(looks_secret(path.as_bytes()), "{path}");
        }
    }

    #[test]
    fn templates_public_keys_and_ordinary_code_are_not() {
        for path in [
            ".env.example",
            ".env.sample",
            "app/.env.template",
            ".env.dist",
            "id_rsa.pub",
            "src/env.ts",
            "src/environment.ts",
            "src/id_token.ts",
            "src/credentials.rs",
            "src/secrets.rs",
            "keyboard.ts",
            ".env/readme.md",
            "monkey",
        ] {
            assert!(!looks_secret(path.as_bytes()), "{path}");
        }
    }
}
