pub trait CredentialStore {
    fn read(&self, key: &str) -> Result<Option<String>, CredentialError>;
    fn write(&self, key: &str, secret: &str) -> Result<(), CredentialError>;
    fn remove(&self, key: &str) -> Result<(), CredentialError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CredentialError;
