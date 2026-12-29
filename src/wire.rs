use crate::*;
use quinn::{crypto::rustls::QuicClientConfig, Connection, Endpoint};
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use std::net::SocketAddr;
use tokio::time::timeout;
pub fn shared_range(ip: std::net::Ipv4Addr) -> bool {
    matches!(ip.octets(), [100, 64..=127, _, _])
}

pub fn lan(addr: SocketAddr) -> bool {
    matches!(addr.ip(),std::net::IpAddr::V4(i) if i.is_private()||i.is_loopback()||i.is_link_local())
}
pub fn endpoint(addr: SocketAddr) -> Result<Endpoint> {
    let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()])?;
    let mut server = quinn::ServerConfig::with_single_cert(
        vec![cert.cert.der().clone()],
        rustls::pki_types::PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der()).into(),
    )?;
    server.migration(false);
    let mut tr = quinn::TransportConfig::default();
    tr.keep_alive_interval(Some(Duration::from_secs(2)))
        .max_idle_timeout(Some(Duration::from_secs(8).try_into()?))
        .max_concurrent_bidi_streams(8u32.into())
        .max_concurrent_uni_streams(0u32.into());
    let tr = Arc::new(tr);
    server.transport_config(tr.clone());
    let mut ep = Endpoint::server(server, addr)?;
    // TLS certificates are ephemeral. Authenticate both persistent identities
    // against this exact TLS session before dispatching any application request.
    let verifier = SessionCert::new();
    let tls = rustls::ClientConfig::builder_with_provider(verifier.0.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let mut client = quinn::ClientConfig::new(Arc::new(QuicClientConfig::try_from(tls)?));
    client.transport_config(tr);
    ep.set_default_client_config(client);
    Ok(ep)
}
pub struct Identity(pub Ed25519KeyPair);
impl Identity {
    pub fn new(seed: &[u8]) -> Result<Self> {
        Ok(Self(
            Ed25519KeyPair::from_seed_unchecked(seed).map_err(|_| anyhow::anyhow!("identity"))?,
        ))
    }
    pub fn id(&self) -> String {
        B64.encode(self.0.public_key().as_ref())
    }
    pub async fn auth(&self, c: &Connection, client: bool) -> Result<(String, String)> {
        let mut binding = [0; 32];
        c.export_keying_material(&mut binding, b"netpilot-v1", b"")
            .map_err(|_| anyhow::anyhow!("TLS exporter"))?;
        let (mut tx, mut rx) = if client {
            c.open_bi().await?
        } else {
            c.accept_bi().await?
        };
        let mut msg = binding.to_vec();
        msg.push(client as u8);
        tx.write_all(self.0.public_key().as_ref()).await?;
        tx.write_all(self.0.sign(&msg).as_ref()).await?;
        tx.finish()?;
        let peer = rx.read_to_end(96).await?;
        ensure!(peer.len() == 96);
        msg[32] = (!client) as u8;
        UnparsedPublicKey::new(&ED25519, &peer[..32])
            .verify(&msg, &peer[32..])
            .map_err(|_| anyhow::anyhow!("身份验证失败"))?;
        Ok((
            B64.encode(&peer[..32]),
            binding[..5].iter().map(|x| format!("{x:02X}")).collect(),
        ))
    }
}
pub async fn send(mut s: quinn::SendStream, v: &V, bytes: &[u8]) -> Result<()> {
    let h = serde_json::to_vec(v)?;
    ensure!(h.len() <= 1048576);
    s.write_all(&(h.len() as u32).to_be_bytes()).await?;
    s.write_all(&h).await?;
    s.write_all(bytes).await?;
    s.finish()?;
    Ok(())
}
pub async fn read(mut r: quinn::RecvStream, limit: usize) -> Result<(V, Vec<u8>)> {
    let v = header(&mut r).await?;
    Ok((v, r.read_to_end(limit).await?))
}
pub async fn header(r: &mut quinn::RecvStream) -> Result<V> {
    let mut len = [0; 4];
    r.read_exact(&mut len).await?;
    let n = u32::from_be_bytes(len) as usize;
    ensure!(n <= 1048576);
    let mut h = vec![0; n];
    r.read_exact(&mut h).await?;
    Ok(serde_json::from_slice(&h)?)
}
pub async fn rpc(c: &Connection, q: V) -> Result<(V, Vec<u8>)> {
    rpc_bytes(c, q, &[]).await
}
pub async fn rpc_bytes(c: &Connection, q: V, bytes: &[u8]) -> Result<(V, Vec<u8>)> {
    let seconds = if q["op"] == "delegate_task" { 235 } else { 65 };
    timeout(Duration::from_secs(seconds), async {
        let (tx, rx) = c.open_bi().await?;
        send(tx, &q, bytes).await?;
        let (v, b) = read(rx, 32 << 20).await?;
        if let Some(e) = v["error"].as_str() {
            bail!("{e}")
        }
        Ok((v, b))
    })
    .await?
}
#[derive(Debug)]
struct SessionCert(Arc<rustls::crypto::CryptoProvider>);

impl SessionCert {
    // Keep the verifier on the same ring provider as Quinn.
    #[allow(deprecated)]
    fn new() -> Arc<Self> {
        Arc::new(Self(Arc::new(rustls::crypto::ring::default_provider())))
    }
}

impl rustls::client::danger::ServerCertVerifier for SessionCert {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn large_frame_roundtrip() -> Result<()> {
        let a = endpoint("127.0.0.1:0".parse()?)?;
        let b = endpoint("127.0.0.1:0".parse()?)?;
        let key = Identity::new(&random()?)?;
        let peer = key.id();
        let addr = b.local_addr()?;
        let server = tokio::spawn(async move {
            let c = b.accept().await.context("listener")?.await?;
            let (id, code) = Identity::new(&random()?)?.auth(&c, false).await?;
            ensure!(id == peer);
            let (tx, rx) = c.accept_bi().await?;
            let (v, _) = read(rx, 0).await?;
            ensure!(v["op"] == "frame");
            send(tx, &json!({"code":code}), &vec![17; 2 << 20]).await?;
            c.closed().await;
            Ok::<_, anyhow::Error>(())
        });
        let c = a.connect(addr, "localhost")?.await?;
        let (_, code) = key.auth(&c, true).await?;
        let (v, bytes) = rpc(&c, json!({"op":"frame"})).await?;
        assert_eq!(v["code"], code);
        assert_eq!(bytes, vec![17; 2 << 20]);
        c.close(0u32.into(), b"done");
        server.await??;
        Ok(())
    }
}
