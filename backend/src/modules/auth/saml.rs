//! SP-initiated SAML browser sign-in using the IdP certificate configured by a superadmin.
use std::time::SystemTime;

use saml_rs::{
    metadata::{generate_idp_metadata, Endpoint, IdpMetadataConfig},
    raw::Binding,
    AcsEndpoint, AudienceValidationPolicy, BrowserInput, EntityId, FormField, IdpDescriptor,
    MessageId, MetadataTrustPolicy, NameIdCreationPolicy, NameIdFormat, PendingAuthnRequest,
    RelayStateParam, ReplayPolicy, ResponseSignaturePolicy, Saml, SamlError, SamlValidationContext,
    Sp, SpConfig, SpValidationPolicy, SsoResponse, SsoResponseBinding, StartSso,
    VerifiedXmlSignatureCoverage,
};

pub(super) struct SamlProvider {
    pub sso_url: String,
    pub entity_id: String,
    pub certificate: String,
}

impl SamlProvider {
    pub fn descriptor(&self) -> Result<IdpDescriptor, SamlError> {
        let (rest, pem) = x509_parser::pem::parse_x509_pem(self.certificate.as_bytes())
            .map_err(|_| SamlError::Invalid("Invalid IdP signing certificate.".into()))?;
        if pem.label != "CERTIFICATE"
            || !rest.iter().all(u8::is_ascii_whitespace)
            || pem.parse_x509().is_err()
        {
            return Err(SamlError::Invalid(
                "Invalid IdP signing certificate.".into(),
            ));
        }
        let metadata = generate_idp_metadata(&IdpMetadataConfig {
            entity_id: self.entity_id.clone(),
            signing_certs: vec![self.certificate.clone()],
            single_sign_on_service: vec![Endpoint::new(Binding::Redirect, &self.sso_url)],
            ..Default::default()
        })?;
        // This metadata is built locally from the administrator's pinned certificate.
        IdpDescriptor::from_metadata_xml_for(
            EntityId::try_new(&self.entity_id)?,
            &metadata,
            MetadataTrustPolicy::UnsignedForCompatibility,
        )
    }
}

fn service_provider(callback: &str, acs: AcsEndpoint) -> Result<Saml<Sp>, SamlError> {
    Saml::sp(
        SpConfig::builder(EntityId::try_new(callback)?)
            .acs_endpoint(acs)
            .name_id_format(NameIdFormat::EmailAddress)
            .validation(SpValidationPolicy {
                responses: ResponseSignaturePolicy::RequireSigned,
                audience: AudienceValidationPolicy::Validate,
                name_id_creation: NameIdCreationPolicy::AllowCreate,
                ..SpValidationPolicy::recommended()
            })
            .build()?,
    )
}

pub(super) fn start(
    provider: &SamlProvider,
    callback: &str,
    state: &str,
) -> Result<(String, String), SamlError> {
    let sp = service_provider(callback, AcsEndpoint::post(callback)?)?;
    let start = sp.start_sso(
        &provider.descriptor()?,
        StartSso::redirect()
            .relay_state(RelayStateParam::try_from_option(Some(state))?)
            .response_binding(SsoResponseBinding::Post),
    )?;
    Ok((
        start.outbound.redirect_url()?.to_string(),
        start.pending.id().as_str().to_owned(),
    ))
}

pub(super) fn verify(
    provider: &SamlProvider,
    callback: &str,
    state: &str,
    request_id: &str,
    response: String,
) -> Result<Option<String>, SamlError> {
    let idp = provider.descriptor()?;
    let acs = AcsEndpoint::post(callback)?;
    let sp = service_provider(callback, acs.clone())?;
    let pending = PendingAuthnRequest::try_new(
        MessageId::try_new(request_id)?,
        RelayStateParam::try_from_option(Some(state))?,
        acs,
        SsoResponseBinding::Post,
        idp.entity_id().clone(),
    )?;
    // The signed response binds to the unique request ID. The database atomically
    // consumes its RelayState before this function runs, across all app replicas.
    let session = sp.finish_sso(
        &idp,
        &pending,
        BrowserInput::<SsoResponse>::post(vec![
            FormField::new("RelayState", state),
            FormField::new("SAMLResponse", response),
        ]),
        SamlValidationContext::new(SystemTime::now(), ReplayPolicy::DisabledForCompatibility),
    )?;
    if !session.verified_xml_signatures().iter().any(|sig| {
        matches!(
            sig.coverage(),
            VerifiedXmlSignatureCoverage::ResponseRoot
                | VerifiedXmlSignatureCoverage::ResponseRootAndConsumedAssertion
        )
    }) {
        return Err(SamlError::Invalid(
            "The SAML response must be signed.".into(),
        ));
    }
    let name = session.name_id();
    Ok((name.format() == Some(&NameIdFormat::EmailAddress)
        && crate::util::valid_email(name.value()))
    .then(|| name.value().to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use saml_rs::{
        AssertionSignaturePolicy, AuthnRequest, CertificatePem, Credentials, IdpConfig, NameId,
        PrivateKeyPem, RespondSso, SpDescriptor, SsoEndpoint, Subject,
    };

    #[test]
    fn signed_response_requires_the_matching_request_and_identity_provider() {
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_RSA_SHA256).unwrap();
        let cert = rcgen::CertificateParams::new(vec!["idp.example.com".to_owned()])
            .unwrap()
            .self_signed(&key)
            .unwrap()
            .pem();
        let provider = SamlProvider {
            sso_url: "https://idp.example.com/sso".into(),
            entity_id: "https://idp.example.com/metadata".into(),
            certificate: cert.clone(),
        };
        let callback = "https://sp.example.com/api/auth/oauth/company/callback";
        let state = "test-relay-state";
        let (url, request_id) = start(&provider, callback, state).unwrap();
        let url = reqwest::Url::parse(&url).unwrap();
        let sp = Saml::sp(
            SpConfig::builder(EntityId::try_new(callback).unwrap())
                .acs_endpoint(AcsEndpoint::post(callback).unwrap())
                .validation(SpValidationPolicy {
                    assertions: AssertionSignaturePolicy::RequireSigned,
                    ..SpValidationPolicy::recommended()
                })
                .build()
                .unwrap(),
        )
        .unwrap();
        let sp = SpDescriptor::from_metadata_xml_for(
            EntityId::try_new(callback).unwrap(),
            sp.metadata_xml(),
            MetadataTrustPolicy::UnsignedForCompatibility,
        )
        .unwrap();
        let idp = Saml::idp(
            IdpConfig::builder(EntityId::try_new(&provider.entity_id).unwrap())
                .sso_endpoint(SsoEndpoint::redirect(&provider.sso_url).unwrap())
                .credentials(Credentials {
                    signing_key: Some(PrivateKeyPem::new(key.serialize_pem())),
                    signing_certificate: Some(CertificatePem::new(cert)),
                    ..Default::default()
                })
                .build()
                .unwrap(),
        )
        .unwrap();
        let request = idp
            .receive_sso(
                &sp,
                BrowserInput::<AuthnRequest>::redirect(url.query().unwrap()),
                SamlValidationContext::new(
                    SystemTime::now(),
                    ReplayPolicy::DisabledForCompatibility,
                ),
            )
            .unwrap();
        let subject = || {
            Subject::new(
                NameId::new("alex@example.com", Some(NameIdFormat::EmailAddress)),
                vec![],
            )
        };
        let respond = |options| {
            idp.respond_sso(&sp, &request, subject(), options)
                .unwrap()
                .post_form()
                .unwrap()
                .fields()
                .iter()
                .find(|field| field.name() == "SAMLResponse")
                .unwrap()
                .value()
                .to_owned()
        };
        let response = respond(RespondSso::post().sign_response());
        assert_eq!(
            verify(&provider, callback, state, &request_id, response.clone())
                .unwrap()
                .as_deref(),
            Some("alex@example.com"),
        );
        assert!(verify(
            &provider,
            callback,
            state,
            "_unrelated_request",
            response.clone()
        )
        .is_err());
        assert!(verify(
            &provider,
            "https://other.example.com/acs",
            state,
            &request_id,
            response.clone()
        )
        .is_err());
        assert!(verify(
            &provider,
            callback,
            state,
            &request_id,
            respond(RespondSso::post())
        )
        .is_err());
        let wrong_issuer = SamlProvider {
            entity_id: "https://other.example.com/idp".into(),
            ..provider
        };
        assert!(verify(&wrong_issuer, callback, state, &request_id, response).is_err());
    }
}
