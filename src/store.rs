//! The accounts file (`name hash` per line) and the password hashes (Argon2id, PHC strings).

use std::collections::HashMap;
use std::path::Path;

use argon2::Argon2;
use password_hash::rand_core::OsRng;
use password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};

pub fn hash(password: &str) -> Result<String, password_hash::Error> {
    let salt = SaltString::generate(&mut OsRng);
    Ok(Argon2::default()
        .hash_password(password.as_bytes(), &salt)?
        .to_string())
}

pub fn verify(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|h| {
        Argon2::default()
            .verify_password(password.as_bytes(), &h)
            .is_ok()
    })
}

pub fn parse(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|line| line.trim().split_once(' '))
        .map(|(name, hash)| (name.to_lowercase(), hash.trim().to_owned()))
        .collect()
}

pub fn format(accounts: &HashMap<String, String>) -> String {
    let mut lines: Vec<String> = accounts.iter().map(|(n, h)| format!("{n} {h}\n")).collect();
    lines.sort();
    lines.concat()
}

/// Writes through a temporary file, so a crash never leaves half a file.
pub fn write(file: &Path, text: &str) -> std::io::Result<()> {
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_round_trip() {
        let h = hash("секрет 1").unwrap();
        assert!(verify("секрет 1", &h));
        assert!(!verify("секрет 2", &h));
        assert!(!verify("x", "not a hash"));
    }

    #[test]
    fn file_round_trip() {
        let mut accounts = HashMap::new();
        accounts.insert("steve".to_owned(), "$argon2id$v=19$abc".to_owned());
        accounts.insert("alex".to_owned(), "$argon2id$v=19$def".to_owned());
        let text = format(&accounts);
        assert_eq!(text, "alex $argon2id$v=19$def\nsteve $argon2id$v=19$abc\n");
        assert_eq!(parse(&text), accounts);
        assert_eq!(
            parse("Steve h\n\n  \n").get("steve").map(String::as_str),
            Some("h")
        );
    }
}
