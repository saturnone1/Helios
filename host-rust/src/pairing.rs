//! GameStream v7 host identity and PIN-authenticated certificate enrollment.
use openssl::{
    asn1::Asn1Time,
    bn::{BigNum, MsbOption},
    hash::MessageDigest,
    memcmp,
    pkey::{PKey, Private},
    rand::rand_bytes,
    rsa::Rsa,
    sha::sha256,
    sign::{Signer, Verifier},
    ssl::{SslAcceptor, SslMethod, SslVerifyMode},
    symm::{Cipher, Crypter, Mode},
    x509::{X509, X509NameBuilder},
};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Construct a generic rejection without copying any wire secrets into diagnostics.
fn rejected() -> io::Error {
    io::Error::other("invalid pairing exchange")
}

/// Display the same DER digest used to identify an authenticated session owner.
pub fn fingerprint(encoded: &str) -> Option<String> {
    let cert = X509::from_pem(&hex::decode(encoded).ok()?).ok()?;
    Some(hex::encode(sha256(&cert.to_der().ok()?)))
}

/// Persistent process identity, enrolled leaf certificates and bounded in-flight exchanges.
pub struct Pairing {
    key: PKey<Private>,
    cert: X509,
    dir: PathBuf,
    clients: Vec<X509>,
    dormant: Vec<X509>,
    active: BTreeMap<String, Exchange>,
}
/// A client must complete each step once before expiry.
struct Exchange {
    request: u64,
    end: Instant,
    cert: X509,
    key: [u8; 16],
    phase: Phase,
}
/// Secrets retained for the next expected wire message.
enum Phase {
    Challenge,
    Response([u8; 16], [u8; 16]),
    Proof([u8; 16], Vec<u8>),
}

/// Apply GameStream's fixed-block AES operation without padding.
fn crypt(key: &[u8; 16], mode: Mode, data: &[u8]) -> io::Result<Vec<u8>> {
    let cipher = Cipher::aes_128_ecb();
    let mut c = Crypter::new(cipher, mode, key, None)?;
    c.pad(false);
    let mut out = vec![0; data.len() + 16];
    let n = c.update(data, &mut out)?;
    let n = n + c.finalize(&mut out[n..])?;
    out.truncate(n);
    Ok(out)
}
impl Pairing {
    /// Load or atomically publish the profile-local RSA identity and load enrolled peers.
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("identity.pem");
        if !path.try_exists()? {
            let key = PKey::from_rsa(Rsa::generate(2048)?)?;
            let mut name = X509NameBuilder::new()?;
            name.append_entry_by_text("CN", "Sunshine Rust Host")?;
            let name = name.build();
            let mut cert = X509::builder()?;
            cert.set_version(2)?;
            let mut serial = BigNum::new()?;
            serial.rand(128, MsbOption::ONE, false)?;
            cert.set_serial_number(serial.to_asn1_integer()?.as_ref())?;
            cert.set_subject_name(&name)?;
            cert.set_issuer_name(&name)?;
            cert.set_pubkey(&key)?;
            cert.set_not_before(Asn1Time::days_from_now(0)?.as_ref())?;
            cert.set_not_after(Asn1Time::days_from_now(3650)?.as_ref())?;
            cert.sign(&key, MessageDigest::sha256())?;
            let mut pem = cert.build().to_pem()?;
            pem.extend(key.private_key_to_pem_pkcs8()?);
            super::profile::replace(&path, std::str::from_utf8(&pem).map_err(|_| rejected())?)?;
        }
        let pem = fs::read(path)?;
        let key = PKey::private_key_from_pem(&pem)?;
        let cert = X509::from_pem(&pem)?;
        if !key.public_eq(cert.public_key()?.as_ref()) {
            return Err(rejected());
        }
        let read = |name: &str| -> io::Result<Vec<X509>> {
            match fs::read(dir.join(name)) {
                Ok(bytes) if bytes.is_empty() => Ok(vec![]),
                Ok(bytes) => Ok(X509::stack_from_pem(&bytes)?),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
                Err(e) => Err(e),
            }
        };
        let clients = read("clients.pem")?;
        let dormant = read("disabled-clients.pem")?;
        Ok(Self {
            key,
            cert,
            dir: dir.into(),
            clients,
            dormant,
            active: BTreeMap::new(),
        })
    }
    /// Build an mTLS acceptor with the enrolled peers as its only trust anchors.
    pub fn tls(&self) -> io::Result<SslAcceptor> {
        let mut b = SslAcceptor::mozilla_intermediate_v5(SslMethod::tls_server())?;
        b.set_private_key(&self.key)?;
        b.set_certificate(&self.cert)?;
        b.check_private_key()?;
        let mut store = openssl::x509::store::X509StoreBuilder::new()?;
        // Trust individual enrolled leaves even when multiple clients share an issuer name.
        store.set_flags(openssl::x509::verify::X509VerifyFlags::PARTIAL_CHAIN)?;
        for peer in &self.clients {
            store.add_cert(peer.clone())?;
        }
        b.set_verify_cert_store(store.build())?;
        b.set_verify_depth(0);
        b.set_verify(SslVerifyMode::PEER | SslVerifyMode::FAIL_IF_NO_PEER_CERT);
        Ok(b.build())
    }
    /// List fingerprints of certificates that completed enrollment.
    pub fn devices(&self) -> io::Result<Vec<(String, bool)>> {
        self.clients
            .iter()
            .map(|c| (c, true))
            .chain(
                self.dormant
                    .iter()
                    .filter(|c| !self.clients.contains(c))
                    .map(|c| (c, false)),
            )
            .map(|(cert, enabled)| Ok((hex::encode(sha256(&cert.to_der()?)), enabled)))
            .collect()
    }
    /// Keep the active PEM compatible with older hosts. Write the inactive copy before disabling.
    pub fn change_device(&mut self, fingerprint: &str, action: &str) -> io::Result<Vec<[u8; 32]>> {
        let selected = |c: &X509| -> bool {
            action == "forget-all"
                || c.to_der()
                    .is_ok_and(|der| hex::encode(sha256(&der)) == fingerprint)
        };
        let targets: Vec<_> = self
            .clients
            .iter()
            .chain(&self.dormant)
            .filter(|c| selected(c))
            .cloned()
            .collect();
        if targets.is_empty() {
            return Err(io::Error::other("Device list changed."));
        }
        let mut clients = self.clients.clone();
        let mut dormant = self.dormant.clone();
        match action {
            "disable" if clients.iter().any(selected) => {
                for c in &targets {
                    if !dormant.contains(c) {
                        dormant.push(c.clone());
                    }
                }
                clients.retain(|c| !selected(c));
            }
            "enable" if !clients.iter().any(selected) => {
                clients.push(targets[0].clone());
            }
            "forget" | "forget-all" => {
                dormant.retain(|c| !selected(c));
                clients.retain(|c| !selected(c));
            }
            _ => return Err(io::Error::other("Device state changed.")),
        }
        let persist = |name: &str, certs: &[X509]| -> io::Result<()> {
            let mut pem = vec![];
            for cert in certs {
                pem.extend(cert.to_pem()?);
            }
            super::profile::replace(
                &self.dir.join(name),
                std::str::from_utf8(&pem).map_err(|_| rejected())?,
            )
        };
        if dormant != self.dormant {
            persist("disabled-clients.pem", &dormant)?;
            self.dormant = dormant;
        }
        if clients != self.clients {
            persist("clients.pem", &clients)?;
            self.clients = clients;
        }
        self.active.retain(|_, exchange| !selected(&exchange.cert));
        targets.iter().map(|c| Ok(sha256(&c.to_der()?))).collect()
    }
    /// Recheck the presenting device after receiving a request and before launching.
    pub fn enabled(&self, owner: [u8; 32]) -> bool {
        self.clients
            .iter()
            .any(|c| c.to_der().is_ok_and(|der| sha256(&der) == owner))
    }
    /// Confirm that the TLS peer itself is an enrolled leaf.
    pub fn trusted(&self, peer: &X509) -> bool {
        self.clients.iter().any(|cert| cert == peer)
    }
    /// Report unfinished PIN proofs when their protocol deadline passes.
    pub fn expire(&mut self) {
        self.active.retain(|id, e| {
            let live = e.end > Instant::now();
            if !live {
                super::events::record("Pairing proof expired", Some(e.request));
                println!(
                    "pair {} expired during verification device={id:?}",
                    e.request
                );
            }
            live
        });
    }
    /// Bind a validated operator PIN to this registration and release the public certificate.
    pub fn begin(
        &mut self,
        request: u64,
        id: &str,
        cert: &str,
        salt: &str,
        pin: [u8; 4],
    ) -> io::Result<String> {
        self.expire();
        if id.is_empty() || id.len() > 128 || self.active.contains_key(id) || self.active.len() >= 8
        {
            return Err(rejected());
        }
        let mut salt = hex::decode(salt).map_err(|_| rejected())?;
        if salt.len() != 16 {
            return Err(rejected());
        }
        salt.extend(pin);
        let cert = X509::from_pem(&hex::decode(cert).map_err(|_| rejected())?)?;
        if self.dormant.contains(&cert) && !self.clients.contains(&cert) {
            return Err(rejected());
        }
        let pubkey = cert.public_key()?;
        if pubkey.rsa()?.size() != 256 || !cert.verify(&pubkey)? {
            return Err(rejected());
        }
        let reply = hex::encode(self.cert.to_pem()?);
        self.active.insert(
            id.into(),
            Exchange {
                request,
                end: Instant::now() + Duration::from_secs(30),
                cert,
                key: sha256(&salt)[..16].try_into().unwrap(),
                phase: Phase::Challenge,
            },
        );
        Ok(format!("<paired>1</paired><plaincert>{reply}</plaincert>"))
    }
    /// Consume one step and publish trust only after validating both PIN transcript and signature.
    pub fn advance(&mut self, id: &str, step: &str, input: &str) -> io::Result<String> {
        let e = self.active.remove(id).ok_or_else(rejected)?;
        let request = e.request;
        if Instant::now() >= e.end {
            println!("pair {request} expired");
            return Err(rejected());
        }
        let result = self.advance_exchange(id, step, input, e);
        if result.is_err() {
            super::events::record("Pairing proof rejected", Some(request));
            println!("pair {request} rejected device={id:?} stage={step}");
        }
        result
    }
    /// Verify one protocol message against the consumed exchange.
    fn advance_exchange(
        &mut self,
        id: &str,
        step: &str,
        input: &str,
        mut e: Exchange,
    ) -> io::Result<String> {
        let request = e.request;
        let data = hex::decode(input).map_err(|_| rejected())?;
        let (field, payload) = match (&e.phase, step, data.len()) {
            (Phase::Challenge, "clientchallenge", 16) => {
                let mut checked = crypt(&e.key, Mode::Decrypt, &data)?;
                let mut secret = [0; 16];
                rand_bytes(&mut secret)?;
                let mut challenge = [0; 16];
                rand_bytes(&mut challenge)?;
                checked.extend(self.cert.signature().as_slice());
                checked.extend(secret);
                let mut plain = sha256(&checked).to_vec();
                plain.extend(challenge);
                e.phase = Phase::Response(secret, challenge);
                ("challengeresponse", crypt(&e.key, Mode::Encrypt, &plain)?)
            }
            (Phase::Response(secret, challenge), "serverchallengeresp", 32) => {
                let mut signer = Signer::new(MessageDigest::sha256(), &self.key)?;
                let mut proof = secret.to_vec();
                proof.extend(signer.sign_oneshot_to_vec(secret)?);
                e.phase = Phase::Proof(*challenge, crypt(&e.key, Mode::Decrypt, &data)?);
                ("pairingsecret", proof)
            }
            (Phase::Proof(challenge, hash), "clientpairingsecret", 272) => {
                let (secret, signature) = data.split_at(16);
                let mut transcript = challenge.to_vec();
                transcript.extend(e.cert.signature().as_slice());
                transcript.extend(secret);
                let pubkey = e.cert.public_key()?;
                let mut verifier = Verifier::new(MessageDigest::sha256(), &pubkey)?;
                if !memcmp::eq(hash, &sha256(&transcript))
                    || !verifier.verify_oneshot(signature, secret)?
                {
                    return Err(rejected());
                }
                if !self.trusted(&e.cert) {
                    let mut pem = Vec::new();
                    for cert in self.clients.iter().chain(std::iter::once(&e.cert)) {
                        pem.extend(cert.to_pem()?);
                    }
                    super::profile::replace(
                        &self.dir.join("clients.pem"),
                        std::str::from_utf8(&pem).map_err(|_| rejected())?,
                    )?;
                    self.clients.push(e.cert);
                }
                super::events::record("Device enrolled", Some(request));
                println!("pair {request} enrolled device={id:?}");
                return Ok("<paired>1</paired>".into());
            }
            _ => return Err(rejected()),
        };
        self.active.insert(id.into(), e);
        Ok(format!(
            "<paired>1</paired><{field}>{}</{field}>",
            hex::encode(payload)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Invalid salt, client identity, phase transitions and proofs must never enroll a client.
    #[test]
    fn failures_do_not_publish_trust() {
        let mut nonce = [0; 16];
        rand_bytes(&mut nonce).unwrap();
        let dir = std::env::temp_dir().join(hex::encode(nonce));
        fs::create_dir(&dir).unwrap();
        let mut host = Pairing::open(&dir).unwrap();
        let cert = hex::encode(host.cert.to_pem().unwrap());
        let salt = hex::encode(nonce);
        assert!(host.begin(1, "a", &cert, "00", *b"1234").is_err());
        assert!(host.begin(1, "a", "abcd", &salt, *b"1234").is_err());
        assert!(host.begin(1, "a", &cert, &salt, *b"1234").is_ok());
        assert!(host.begin(1, "a", &cert, &salt, *b"1234").is_err());
        assert!(
            host.advance("a", "serverchallengeresp", &"00".repeat(32))
                .is_err()
        );
        assert!(
            host.advance("a", "clientchallenge", &"00".repeat(16))
                .is_err()
        );
        host.begin(1, "a", &cert, &salt, *b"1234").unwrap();
        host.advance("a", "clientchallenge", &"00".repeat(16))
            .unwrap();
        host.advance("a", "serverchallengeresp", &"00".repeat(32))
            .unwrap();
        assert!(
            host.advance("a", "clientpairingsecret", &"00".repeat(272))
                .is_err()
        );
        assert!(host.clients.is_empty());
        assert!(!dir.join("clients.pem").exists());
        let reopened = Pairing::open(&dir).unwrap();
        assert_eq!(reopened.cert, host.cert);
        fs::remove_dir_all(dir).unwrap();
    }
}
