use std::collections::BTreeSet;

use tonic::transport::CertificateDer;
use tonic::Status;
use tracing::warn;
use uuid::Uuid;
use x509_parser::extensions::GeneralName;
use x509_parser::prelude::{FromDer, ParsedExtension, X509Certificate};

const SAN_URI_PREFIX: &str = "urn:restoerp:tenant:";
const SAN_DNS_PREFIX: &str = "tenant-";
const SUBJECT_CN_PREFIX: &str = "tenant:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CertTenantError {
    InvalidCertificate,
    MalformedTenantClaim,
    ConflictingTenantClaims,
}

fn parse_claim_candidate(
    raw: &str,
    prefix: &str,
    out: &mut BTreeSet<Uuid>,
) -> Result<bool, CertTenantError> {
    let Some(rest) = raw.strip_prefix(prefix) else {
        return Ok(false);
    };
    let uuid_str = rest.trim();
    let parsed = Uuid::parse_str(uuid_str).map_err(|_| CertTenantError::MalformedTenantClaim)?;
    out.insert(parsed);
    Ok(true)
}

/// يستخرج معرّف المستأجر من شهادة العميل الورقية (leaf certificate DER) بدون أي `unwrap`/`expect`:
/// - `SAN` من نوع `URI`: `urn:restoerp:tenant:<uuid>`
/// - `SAN` من نوع `DNS`: مطابقة تامة لصيغة `tenant-<uuid>`
/// - `Subject CN`: `tenant:<uuid>`
///
/// يرفض فوراً أي ادعاء يحمل إحدى البادئات بقيمة UUID غير صالحة أو أي تعارض بين أكثر من معرّف.
pub fn extract_cert_tenant_id(cert_der: &[u8]) -> Result<Option<Uuid>, CertTenantError> {
    let (_, cert) = X509Certificate::from_der(cert_der)
        .map_err(|_| CertTenantError::InvalidCertificate)?;

    let mut matches = BTreeSet::new();

    for ext in cert.extensions() {
        if let ParsedExtension::SubjectAlternativeName(san) = ext.parsed_extension() {
            for gn in &san.general_names {
                match gn {
                    GeneralName::URI(uri) => {
                        let _ = parse_claim_candidate(uri, SAN_URI_PREFIX, &mut matches)?;
                    }
                    GeneralName::DNSName(dns) => {
                        let _ = parse_claim_candidate(dns, SAN_DNS_PREFIX, &mut matches)?;
                    }
                    _ => {}
                }
            }
        }
    }

    for cn in cert.subject().iter_common_name() {
        if let Ok(cn_str) = cn.as_str() {
            let _ = parse_claim_candidate(cn_str.trim(), SUBJECT_CN_PREFIX, &mut matches)?;
        }
    }

    if matches.len() > 1 {
        return Err(CertTenantError::ConflictingTenantClaims);
    }
    Ok(matches.into_iter().next())
}

/// يطابق هوية المستأجر بين شهادة العميل الورقية (`peer_certs()[0]`) و`JWT` (Fail-Closed).
/// يُحظر تسجيل نص الشهادة أو `Subject` أو قيمة `JWT`.
pub fn verify_peer_cert_tenant(
    peer_certs: Option<&[CertificateDer<'_>]>,
    jwt_tenant_id: Uuid,
    allow_insecure_local: bool,
    require_cert_tenant_claim: bool,
) -> Result<(), Status> {
    let Some(certs) = peer_certs.filter(|c| !c.is_empty()) else {
        if allow_insecure_local {
            return Ok(());
        }
        warn!(reason = "missing_client_certificate", "gRPC mTLS check rejected");
        return Err(Status::unauthenticated("client certificate required"));
    };

    let leaf_der = certs[0].as_ref();
    let cert_tenant = match extract_cert_tenant_id(leaf_der) {
        Ok(v) => v,
        Err(CertTenantError::InvalidCertificate) => {
            warn!(reason = "invalid_client_certificate", "gRPC mTLS check rejected");
            return Err(Status::permission_denied("invalid client certificate"));
        }
        Err(CertTenantError::MalformedTenantClaim) => {
            warn!(reason = "malformed_cert_tenant_claim", "gRPC mTLS check rejected");
            return Err(Status::permission_denied("invalid certificate tenant claim"));
        }
        Err(CertTenantError::ConflictingTenantClaims) => {
            warn!(reason = "conflicting_cert_tenant_claims", "gRPC mTLS check rejected");
            return Err(Status::permission_denied("conflicting certificate tenant claims"));
        }
    };

    match cert_tenant {
        None => {
            if require_cert_tenant_claim {
                warn!(reason = "missing_cert_tenant_claim", "gRPC mTLS check rejected");
                return Err(Status::permission_denied("certificate tenant claim required"));
            }
            Ok(())
        }
        Some(tid) => {
            if tid != jwt_tenant_id {
                warn!(reason = "cert_jwt_tenant_mismatch", "gRPC mTLS check rejected");
                return Err(Status::permission_denied("certificate tenant mismatch"));
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcgen::{CertificateParams, DnType, KeyPair, SanType};

    fn make_leaf_der(san_types: Vec<SanType>, cn: Option<&str>) -> Vec<u8> {
        let mut params = CertificateParams::default();
        params.subject_alt_names = san_types;
        if let Some(c) = cn {
            params.distinguished_name.push(DnType::CommonName, c);
        }
        let kp = KeyPair::generate().expect("keypair");
        let cert = params.self_signed(&kp).expect("self signed");
        cert.der().to_vec()
    }

    #[test]
    fn extracts_san_uri_san_dns_and_subject_cn() {
        let a = Uuid::new_v4();
        let der_uri = make_leaf_der(
            vec![SanType::URI(format!("urn:restoerp:tenant:{a}").try_into().unwrap())],
            None,
        );
        assert_eq!(extract_cert_tenant_id(&der_uri), Ok(Some(a)));

        let der_dns = make_leaf_der(
            vec![SanType::DnsName(format!("tenant-{a}").try_into().unwrap())],
            None,
        );
        assert_eq!(extract_cert_tenant_id(&der_dns), Ok(Some(a)));

        let der_cn = make_leaf_der(vec![], Some(&format!("tenant:{a}")));
        assert_eq!(extract_cert_tenant_id(&der_cn), Ok(Some(a)));
    }

    #[test]
    fn rejects_mismatch_conflict_malformed_and_corrupted_der() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();

        // Conflict SAN vs CN
        let conflict_der = make_leaf_der(
            vec![SanType::URI(format!("urn:restoerp:tenant:{a}").try_into().unwrap())],
            Some(&format!("tenant:{b}")),
        );
        assert_eq!(
            extract_cert_tenant_id(&conflict_der),
            Err(CertTenantError::ConflictingTenantClaims)
        );

        // Malformed claim
        let malformed_der = make_leaf_der(
            vec![SanType::URI("urn:restoerp:tenant:not-a-uuid".try_into().unwrap())],
            None,
        );
        assert_eq!(
            extract_cert_tenant_id(&malformed_der),
            Err(CertTenantError::MalformedTenantClaim)
        );

        // Corrupted DER never panics
        assert_eq!(
            extract_cert_tenant_id(&[0xDE, 0xAD, 0xBE, 0xEF]),
            Err(CertTenantError::InvalidCertificate)
        );

        // Tenant mismatch message never leaks either UUID
        let der_a = make_leaf_der(vec![], Some(&format!("tenant:{a}")));
        let certs = [CertificateDer::from(der_a)];
        let err = verify_peer_cert_tenant(Some(&certs), b, false, true).unwrap_err();
        assert_eq!(err.code(), tonic::Code::PermissionDenied);
        assert!(!err.message().contains(&a.to_string()));
        assert!(!err.message().contains(&b.to_string()));
    }

    #[test]
    fn missing_claim_obeys_require_cert_tenant_claim_flag() {
        let a = Uuid::new_v4();
        let plain_der = make_leaf_der(vec![], Some("device-pos-01"));
        let certs = [CertificateDer::from(plain_der)];

        let denied = verify_peer_cert_tenant(Some(&certs), a, false, true);
        assert!(denied.is_err());
        assert_eq!(denied.unwrap_err().code(), tonic::Code::PermissionDenied);

        let allowed = verify_peer_cert_tenant(Some(&certs), a, false, false);
        assert!(allowed.is_ok());

        // No client certificate fails closed when allow_insecure_local == false
        let no_cert = verify_peer_cert_tenant(None, a, false, false);
        assert!(no_cert.is_err());
        assert_eq!(no_cert.unwrap_err().code(), tonic::Code::Unauthenticated);
    }
}
