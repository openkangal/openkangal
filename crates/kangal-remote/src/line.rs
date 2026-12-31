// SPDX-License-Identifier: AGPL-3.0-or-later
//! The encrypted line between two programs: TLS 1.3 alone, both sides prove
//! a bare key, nothing is taken up again from an earlier line and nothing is
//! sent before the other side is known, since that could be played twice.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{AlwaysResolvesClientRawPublicKeys, Resumption};
use rustls::crypto::{ring as arithmetic, verify_tls13_signature_with_raw_key, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, SubjectPublicKeyInfoDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{AlwaysResolvesServerRawPublicKeys, NoServerSessionStorage};
use rustls::version::TLS13;
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, DistinguishedName, ServerConfig,
    ServerConnection, SignatureScheme, StreamOwned,
};

use crate::code::Code;
use crate::{hash, Hash, Identity, RemoteError};

/// To find the other computer, and to agree on the keys.
const MEET: Duration = Duration::from_secs(10);
/// A line that is still for so long is broken: between two questions passes
/// a second or two.
const STILL: Duration = Duration::from_secs(60);

/// Whom one expects at the other end.
#[derive(Clone, Debug)]
pub(crate) enum Expect {
    Key(Hash),
    /// Whoever showed this code.
    Code(Code),
}

impl Expect {
    fn is(&self, key: &Hash) -> bool {
        match self {
            Expect::Key(own) => own == key,
            Expect::Code(code) => code.is_of(key),
        }
    }
}

pub(crate) struct Line {
    pub stream: Box<dyn ReadWrite>,
    /// The hash of the key the other side proved to have.
    pub key: Hash,
}

pub(crate) trait ReadWrite: Read + Write + Send {}
impl<T: Read + Write + Send> ReadWrite for T {}

fn broke(e: impl ToString) -> RemoteError {
    RemoteError::Line(e.to_string())
}

// `ring` is called deprecated for lack of post-quantum key exchange, and nothing is named in
// its place; the other arithmetic needs CMake and an assembler on every system that builds it.
#[allow(deprecated)]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(arithmetic::default_provider())
}

/// What both sides look at: the other one signed with the key it shows.
#[derive(Debug)]
struct Proof {
    provider: Arc<CryptoProvider>,
    /// `None`: any key is let through here, and [`Line::key`] says which.
    expect: Option<Expect>,
    /// Another key was shown.
    stranger: AtomicBool,
}

impl Proof {
    fn signed(
        &self,
        message: &[u8],
        key: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature_with_raw_key(
            message,
            &SubjectPublicKeyInfoDer::from(key.as_ref()),
            signature,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
}

/// Only TLS 1.3 is spoken here.
fn too_old() -> rustls::Error {
    rustls::Error::General("an old kind of line".into())
}

impl ServerCertVerifier for Proof {
    fn verify_server_cert(
        &self,
        key: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let key = hash(key.as_ref());
        match self.expect.as_ref().is_some_and(|e| e.is(&key)) {
            true => Ok(ServerCertVerified::assertion()),
            false => {
                self.stranger.store(true, Ordering::SeqCst);
                Err(rustls::Error::General("another key".into()))
            }
        }
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(too_old())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        key: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.signed(message, key, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.schemes()
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

impl ClientCertVerifier for Proof {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        // Whose it is decides what may be asked: host.rs.
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(too_old())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        key: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.signed(message, key, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.schemes()
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

fn first_key(keys: Option<&[CertificateDer<'static>]>) -> Result<Hash, RemoteError> {
    let own = keys.and_then(<[_]>::first);
    own.map(|k| hash(k.as_ref()))
        .ok_or_else(|| broke("no key was shown"))
}

/// How long the next step may wait before `until`.
fn patience(stream: &TcpStream, until: Instant) -> Result<(), RemoteError> {
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(broke("it is too slow"));
    }
    stream.set_read_timeout(Some(left)).map_err(broke)?;
    stream.set_write_timeout(Some(left)).map_err(broke)
}

fn settled(stream: &TcpStream) -> Result<(), RemoteError> {
    stream.set_read_timeout(Some(STILL)).map_err(broke)?;
    stream.set_write_timeout(Some(STILL)).map_err(broke)
}

/// `tower`, `tower:47341`, `192.168.1.7`, `[fd00::7]:47341`.
fn with_port(address: &str, port: u16) -> String {
    let address = address.trim();
    if address.parse::<std::net::Ipv6Addr>().is_ok() {
        return format!("[{address}]:{port}");
    }
    let after = address.rsplit_once(':').map(|(_, p)| p);
    match after.is_some_and(|p| p.parse::<u16>().is_ok()) {
        true => address.to_owned(),
        false => format!("{address}:{port}"),
    }
}

/// Goes to `address`; `port` where it names none.
pub(crate) fn go(
    address: &str,
    port: u16,
    own: &Identity,
    expect: Expect,
) -> Result<Line, RemoteError> {
    let until = Instant::now() + MEET;
    let mut last = broke("no such computer");
    let mut met = None;
    for at in with_port(address, port).to_socket_addrs().map_err(broke)? {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        match TcpStream::connect_timeout(&at, left) {
            Ok(stream) => {
                met = Some(stream);
                break;
            }
            Err(e) => last = broke(e),
        }
    }
    let mut stream = met.ok_or(last)?;
    let _ = stream.set_nodelay(true);
    let proof = Arc::new(Proof {
        provider: provider(),
        expect: Some(expect),
        stranger: AtomicBool::new(false),
    });
    let mut config = ClientConfig::builder_with_provider(proof.provider.clone())
        .with_protocol_versions(&[&TLS13])
        .map_err(broke)?
        .dangerous()
        .with_custom_certificate_verifier(proof.clone())
        .with_client_cert_resolver(Arc::new(AlwaysResolvesClientRawPublicKeys::new(
            own.key.clone(),
        )));
    config.resumption = Resumption::disabled();
    config.enable_sni = false;
    // The key says who it is, no name.
    let name = ServerName::try_from("openkangal.invalid").map_err(broke)?;
    let mut tls = ClientConnection::new(Arc::new(config), name).map_err(broke)?;
    while tls.is_handshaking() {
        patience(&stream, until)?;
        if let Err(e) = tls.complete_io(&mut stream) {
            return Err(match proof.stranger.load(Ordering::SeqCst) {
                true => RemoteError::Stranger,
                false => broke(e),
            });
        }
    }
    settled(&stream)?;
    Ok(Line {
        key: first_key(tls.peer_certificates())?,
        stream: Box::new(StreamOwned::new(tls, stream)),
    })
}

/// Meets somebody who came.
pub(crate) fn welcome(mut stream: TcpStream, own: &Identity) -> Result<Line, RemoteError> {
    let until = Instant::now() + MEET;
    let _ = stream.set_nodelay(true);
    let proof = Arc::new(Proof {
        provider: provider(),
        expect: None,
        stranger: AtomicBool::new(false),
    });
    let mut config = ServerConfig::builder_with_provider(proof.provider.clone())
        .with_protocol_versions(&[&TLS13])
        .map_err(broke)?
        .with_client_cert_verifier(proof)
        .with_cert_resolver(Arc::new(AlwaysResolvesServerRawPublicKeys::new(
            own.key.clone(),
        )));
    config.session_storage = Arc::new(NoServerSessionStorage {});
    config.send_tls13_tickets = 0;
    config.max_early_data_size = 0;
    let mut tls = ServerConnection::new(Arc::new(config)).map_err(broke)?;
    while tls.is_handshaking() {
        patience(&stream, until)?;
        tls.complete_io(&mut stream).map_err(broke)?;
    }
    settled(&stream)?;
    Ok(Line {
        key: first_key(tls.peer_certificates())?,
        stream: Box::new(StreamOwned::new(tls, stream)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn a_port_is_added_where_none_is_named() {
        for (given, known) in [
            ("tower", "tower:7"),
            (" tower:9 ", "tower:9"),
            ("192.168.1.7", "192.168.1.7:7"),
            ("fd00::7", "[fd00::7]:7"),
            ("[fd00::7]:9", "[fd00::7]:9"),
        ] {
            assert_eq!(with_port(given, 7), known);
        }
    }

    fn meet(expect: impl Fn(&Identity) -> Expect) -> (Result<Line, RemoteError>, bool) {
        let (here, there) = (Identity::new().unwrap(), Identity::new().unwrap());
        let expect = expect(&there);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let own = here.hash;
        let thread = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let line = welcome(stream, &there);
            line.is_ok_and(|mut line| {
                let mut word = [0; 5];
                let read = line.stream.read_exact(&mut word).is_ok();
                read && line.key == own && word == *b"hello"
            })
        });
        let mut line = go(&address, 1, &here, expect);
        if let Ok(line) = &mut line {
            line.stream.write_all(b"hello").unwrap();
            line.stream.flush().unwrap();
        }
        (line, thread.join().unwrap())
    }

    #[test]
    fn each_side_knows_the_key_of_the_other() {
        let (line, heard) = meet(|there| Expect::Key(there.hash));
        assert!(line.is_ok() && heard);
        let (line, heard) = meet(|there| Expect::Code(Code::new(&there.hash).unwrap()));
        assert!(line.is_ok() && heard);
    }

    #[test]
    fn a_stranger_hears_nothing() {
        let (line, heard) = meet(|_| Expect::Key([1; 32]));
        assert_eq!(line.err(), Some(RemoteError::Stranger));
        assert!(!heard);
    }
}
