// SPDX-License-Identifier: MIT
//! Secrets kernoid makes up and says once: in the state they are only encrypted to a key of whoever uses them.

use aws_lc_rs::rsa::{OAEP_SHA256_MGF1SHA256, OaepPublicEncryptingKey, PublicEncryptingKey};
use kernoid_codec::{base64, x509::pem};
use kernoid_tofu::{Attribute, Diagnostic, Error, Object, Path, Result, Value};

const NAME: &str = "public_key";

pub fn public_key() -> Attribute {
    Attribute::string(NAME)
        .required()
        .replaces()
        .check(|value| match value {
            Value::String(key) => encrypting_key(key).map(drop),
            _ => Err("must be a string".into()),
        })
        .describe("An RSA public key of 2048 bits or more, as PEM (`BEGIN PUBLIC KEY`).")
}

/// The key of an object with [`public_key`].
pub struct Key(OaepPublicEncryptingKey);

impl Key {
    pub fn of(planned: &Object) -> Result<Self> {
        encrypting_key(&planned.get::<String>(NAME)?).map(Key).map_err(wrong)
    }

    /// A secret encrypted with RSA-OAEP (SHA-256), as Base64.
    pub fn seal(&self, secret: &str) -> Result<String> {
        let mut encrypted = vec![0; self.0.ciphertext_size()];
        let encrypted = self.0.encrypt(&OAEP_SHA256_MGF1SHA256, secret.as_bytes(), &mut encrypted, None);
        encrypted
            .map(|encrypted| base64::STANDARD.encode(encrypted))
            .map_err(|_| wrong("cannot encrypt the secret: it is too short".into()))
    }
}

fn wrong(message: String) -> Error {
    let detail = format!("The attribute \"{NAME}\" {message}.");
    Diagnostic::error("Invalid value", detail).at(Path::attribute(NAME)).into()
}

/// The key to encrypt with, from its PEM; else what is wrong with it.
fn encrypting_key(text: &str) -> std::result::Result<OaepPublicEncryptingKey, String> {
    let der = pem::decode(text.as_bytes(), "PUBLIC KEY").ok_or("must be a public key as PEM (BEGIN PUBLIC KEY)")?;
    let key = PublicEncryptingKey::from_der(&der).map_err(|_| "must be an RSA key")?;
    if key.key_size_bits() < 2048 {
        return Err("must have 2048 bits or more".into());
    }
    OaepPublicEncryptingKey::new(key).map_err(|_| "must be an RSA key to encrypt with".into())
}
