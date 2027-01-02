use tonic::transport::{Certificate, Channel, ClientTlsConfig, Endpoint, Identity};

/// بناء إعدادات mTLS لعميل Tonic gRPC باستخدام شهادة العميل الصادرة عن step-ca
pub fn build_mtls_tls_config(
    ca_cert_pem: &[u8],
    client_cert_pem: &[u8],
    client_key_pem: &[u8],
    domain_name: &str,
) -> Result<ClientTlsConfig, String> {
    if ca_cert_pem.is_empty() || client_cert_pem.is_empty() || client_key_pem.is_empty() {
        return Err("Missing step-ca CA or client mTLS certificate/key".into());
    }
    let ca = Certificate::from_pem(ca_cert_pem);
    let identity = Identity::from_pem(client_cert_pem, client_key_pem);

    Ok(ClientTlsConfig::new()
        .domain_name(domain_name.to_string())
        .ca_certificate(ca)
        .identity(identity))
}

pub async fn connect_mtls_grpc(
    endpoint_url: &str,
    ca_cert_pem: &[u8],
    client_cert_pem: &[u8],
    client_key_pem: &[u8],
    domain_name: &str,
) -> Result<Channel, String> {
    let tls = build_mtls_tls_config(ca_cert_pem, client_cert_pem, client_key_pem, domain_name)?;
    let endpoint = Endpoint::from_shared(endpoint_url.to_string())
        .map_err(|e| e.to_string())?
        .tls_config(tls)
        .map_err(|e| e.to_string())?;
    endpoint.connect().await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mtls_config_rejects_empty_and_accepts_pem() {
        assert!(build_mtls_tls_config(b"", b"cert", b"key", "mtls-grpc.restoerp.com").is_err());
        let cfg = build_mtls_tls_config(
            b"-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----",
            b"-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----",
            b"-----BEGIN PRIVATE KEY-----\nMIIB\n-----END PRIVATE KEY-----",
            "mtls-grpc.restoerp.com",
        );
        assert!(cfg.is_ok());
    }
}
