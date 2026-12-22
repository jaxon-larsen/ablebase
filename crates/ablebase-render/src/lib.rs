//! Both formats consume the same ordered saved content.
mod document;
mod docx;
mod resolved;
mod typst;
pub use resolved::ResolvedDocument;

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}
